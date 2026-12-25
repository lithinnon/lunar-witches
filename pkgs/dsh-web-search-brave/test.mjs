import assert from 'node:assert/strict'
import test from 'node:test'
import {
  apply,
  BRAVE_LLM_CONTEXT_PROVIDER_ID,
  BRAVE_WEB_SEARCH_PROVIDER_ID,
  cleanText,
  createBraveProvider,
  createKeyResolver,
  mapLlmContextResponse,
  mapWebSearchResponse,
  parseConfig,
  RateLimiter,
} from './index.js'

test('cleanText strips HTML tags, decodes entities, and normalizes whitespace', () => {
  assert.equal(
    cleanText('  <strong>NixOS</strong> &amp; &#x27;flakes&#39;\n\t&nbsp;guide &lt;2026&gt;  '),
    'NixOS & \'flakes\' guide <2026>',
  )
})

test('parseConfig applies defaults and rejects invalid values', () => {
  const defaults = parseConfig()
  assert.equal(defaults.baseURL, 'https://api.search.brave.com/res/v1')
  assert.equal(defaults.apiKeyEnv, 'BRAVE_API_KEY')
  assert.equal(defaults.fallbackApiKeyEnv, 'BRAVE_SEARCH_API_KEY')
  assert.equal(defaults.count, 10)
  assert.equal(defaults.extraSnippets, true)
  assert.equal(defaults.enableLlmContext, true)

  assert.throws(() => parseConfig({ baseURL: 'ftp://example.com' }), /http\(s\)/)
  assert.throws(() => parseConfig({ apiKeyEnv: 'not valid' }), /POSIX/)
  assert.throws(() => parseConfig({ count: 0 }), /integer/)
})

test('mapWebSearchResponse projects title, snippet, extra_snippets summary, and page_age', () => {
  const result = mapWebSearchResponse({
    web: {
      results: [
        {
          title: '<b>NixOS</b> Wiki',
          url: 'https://wiki.nixos.org/',
          description: 'Official <strong>NixOS</strong> wiki &amp; docs.',
          extra_snippets: ['Declarative Linux configuration.', 'Official NixOS wiki & docs.'],
          page_age: '2026-12-01T00:00:00',
        },
        {
          title: 'Minimal Entry',
          url: 'https://example.org/minimal',
          description: 'Plain blurb.',
        },
      ],
    },
  })

  assert.equal(result.truncated, false)
  assert.equal(result.sources.length, 2)
  assert.deepEqual(result.sources[0], {
    url: 'https://wiki.nixos.org/',
    title: 'NixOS Wiki',
    snippet: 'Official NixOS wiki & docs.',
    summary: 'Official NixOS wiki & docs. Declarative Linux configuration.',
    publishedAt: '2026-12-01T00:00:00',
  })
  assert.deepEqual(result.sources[1], {
    url: 'https://example.org/minimal',
    title: 'Minimal Entry',
    snippet: 'Plain blurb.',
  })
})

test('mapLlmContextResponse projects grounding.generic chunks and source metadata', () => {
  const result = mapLlmContextResponse({
    grounding: {
      generic: [
        {
          title: 'NixOS Manual',
          url: 'https://nixos.org/manual',
          snippets: ['Chunk one with details.', 'Chunk two with examples.'],
        },
      ],
    },
    sources: {
      'https://nixos.org/manual': {
        age: ['1 week ago', '2026-12-18'],
      },
    },
  })

  assert.deepEqual(result, {
    truncated: false,
    sources: [
      {
        url: 'https://nixos.org/manual',
        title: 'NixOS Manual',
        snippet: 'Chunk one with details.',
        summary: 'Chunk one with details. Chunk two with examples.',
        publishedAt: '2026-12-18',
      },
    ],
  })
})

test('createKeyResolver prioritizes credentials service over env and apiKeyFile', async () => {
  const config = parseConfig({ apiKeyFile: '/run/secrets/brave_search_api_key' })

  const fromCreds = createKeyResolver({
    ctx: {
      get: key => key === 'credentials'
        ? { resolve: async ref => ref === 'BRAVE_API_KEY' ? { value: 'cred-key' } : undefined }
        : undefined,
    },
    config,
    env: { BRAVE_API_KEY: 'env-key' },
    readTextFile: async () => 'file-key\n',
  })
  assert.equal(await fromCreds(), 'cred-key')

  const fromFile = createKeyResolver({
    ctx: {
      get: key => key === 'credentials'
        ? { resolve: async () => undefined }
        : undefined,
    },
    config,
    env: {},
    readTextFile: async () => 'file-key\n',
  })
  assert.equal(await fromFile(), 'file-key')

  const missing = createKeyResolver({
    ctx: { get: () => undefined },
    config,
    env: {},
    readTextFile: async () => {
      const err = new Error('missing')
      err.code = 'ENOENT'
      throw err
    },
  })
  assert.equal(await missing(), undefined)
})

test('createBraveProvider sends X-Subscription-Token, redirect: error, and handles HTTP errors & aborts', async () => {
  const config = parseConfig({ count: 10, extraSnippets: true })
  const calls = []
  const provider = createBraveProvider({
    mode: 'web',
    config,
    resolveApiKey: async () => 'BSA-test-token',
    limiter: new RateLimiter(100),
    fetchImpl: async (url, init) => {
      calls.push({ url: String(url), init })
      return new Response(JSON.stringify({
        web: {
          results: [
            { title: 'Result', url: 'https://nixos.org', description: 'Hello' },
          ],
        },
      }), { status: 200, headers: { 'content-type': 'application/json' } })
    },
  })

  assert.equal(provider.id, BRAVE_WEB_SEARCH_PROVIDER_ID)
  assert.equal(await provider.ready(), true)
  const out = await provider.search({ query: 'nixos flakes', maxResults: 5 })
  assert.equal(out.sources.length, 1)
  assert.equal(calls.length, 1)
  assert.match(calls[0].url, /^https:\/\/api\.search\.brave\.com\/res\/v1\/web\/search\?/)
  assert.match(calls[0].url, /q=nixos\+flakes/)
  assert.match(calls[0].url, /count=5/)
  assert.match(calls[0].url, /extra_snippets=true/)
  assert.equal(calls[0].init.redirect, 'error')
  assert.equal(calls[0].init.headers['x-subscription-token'], 'BSA-test-token')

  const failing = createBraveProvider({
    mode: 'web',
    config,
    resolveApiKey: async () => 'BSA-test-token',
    limiter: new RateLimiter(100),
    fetchImpl: async () => new Response(JSON.stringify({ error: { detail: 'Rate limit exceeded' } }), { status: 429 }),
  })
  await assert.rejects(
    () => failing.search({ query: 'test' }),
    err => err.code === 'WEB_PROVIDER_ERROR' && /HTTP 429.*Rate limit exceeded/.test(err.message),
  )

  const controller = new AbortController()
  controller.abort(new Error('cancelled'))
  await assert.rejects(
    () => provider.search({ query: 'aborted' }, controller.signal),
    err => err.code === 'WEB_ABORTED',
  )
})

test('apply registers both brave and brave-llm-context providers on ctx.web', () => {
  const registered = []
  apply({
    web: {
      registerSearchProvider: provider => {
        registered.push(provider.id)
        return () => {}
      },
    },
  })
  assert.deepEqual(registered, [BRAVE_WEB_SEARCH_PROVIDER_ID, BRAVE_LLM_CONTEXT_PROVIDER_ID])
})
