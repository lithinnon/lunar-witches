/**
 * Brave Search API providers for DeepSeek Harness (`ctx.web`).
 *
 * Registers two search providers on `ctx.web`:
 * - `brave`: Brave Web Search API (`/res/v1/web/search`) with `extra_snippets`
 * - `brave-llm-context`: Brave LLM Context API (`/res/v1/llm/context`)
 *
 * Credentials resolve per request without ever storing secrets in config or
 * leaking API keys into child shell environments:
 * 1. `ctx.credentials` (if mounted) or `process.env` for `apiKeyEnv` (default `BRAVE_API_KEY`)
 * 2. `ctx.credentials` (if mounted) or `process.env` for `fallbackApiKeyEnv` (default `BRAVE_SEARCH_API_KEY`)
 * 3. `apiKeyFile` (e.g. sops-nix `/run/secrets/brave_search_api_key`), read per call
 *
 * @module dsh-web-search-brave
 */

import { readFile } from 'node:fs/promises'

export const name = 'web-search-brave'
export const inject = ['web']

export const BRAVE_WEB_SEARCH_PROVIDER_ID = 'brave'
export const BRAVE_LLM_CONTEXT_PROVIDER_ID = 'brave-llm-context'
export const BRAVE_DEFAULT_BASE_URL = 'https://api.search.brave.com/res/v1'
export const BRAVE_DEFAULT_COUNT = 10
export const BRAVE_DEFAULT_RPS = 10
export const BRAVE_WEB_MAX_COUNT = 20
export const BRAVE_LLM_CONTEXT_MAX_COUNT = 50

const USER_AGENT = 'dsh-web-search-brave/0.1.0'
const POSIX_ENV_RE = /^[A-Za-z_][A-Za-z0-9_]*$/u
const HEADER_CONTROL_RE = /[\r\n\0\u0001-\u0008\u000b\u000c\u000e-\u001f\u007f]/u
const CARD_SNIPPET_MAX_CHARS = 280

/** Fallback structured error matching `@deepseek-ai/dsh-web`'s `WebError` contract. */
class FallbackWebError extends Error {
  /** @param {string} message @param {string} code @param {ErrorOptions} [options] */
  constructor(message, code, options) {
    super(message, options)
    this.code = code
    this.name = 'WebError'
  }
}

/** @type {typeof FallbackWebError} */
let WebErrorCtor = FallbackWebError

// Prefer the host's genuine `WebError` (subclass of `HarnessError`) when reachable
// via profile/bundle peer resolution; fall back cleanly for standalone paths/tests.
try {
  const mod = await import('@deepseek-ai/dsh-web')
  if (typeof mod?.WebError === 'function') WebErrorCtor = mod.WebError
} catch {
  // Standalone Nix-store path or unit test without `@deepseek-ai/dsh-web` on the resolve path.
}

/**
 * Construct a `WebError` with a stable `code` and optional `cause`.
 * @param {string} message
 * @param {string} code
 * @param {unknown} [cause]
 * @returns {Error & { code: string }}
 */
export function makeWebError(message, code, cause) {
  return new WebErrorCtor(message, code, cause === undefined ? undefined : { cause })
}

/**
 * Validate and normalize plugin configuration.
 * @param {Record<string, unknown> | undefined} raw
 */
export function parseConfig(raw = {}) {
  if (!isRecord(raw)) {
    throw new TypeError('web-search-brave: config must be an object')
  }
  const baseURL = normalizeBaseURL(raw.baseURL === undefined ? BRAVE_DEFAULT_BASE_URL : raw.baseURL)
  const apiKeyEnv = normalizeOptionalEnvName(raw.apiKeyEnv === undefined ? 'BRAVE_API_KEY' : raw.apiKeyEnv, 'apiKeyEnv')
  const fallbackApiKeyEnv = normalizeOptionalEnvName(
    raw.fallbackApiKeyEnv === undefined ? 'BRAVE_SEARCH_API_KEY' : raw.fallbackApiKeyEnv,
    'fallbackApiKeyEnv',
  )
  const apiKeyFile = normalizeOptionalString(raw.apiKeyFile, 'apiKeyFile')
  const count = normalizePositiveInt(raw.count === undefined ? BRAVE_DEFAULT_COUNT : raw.count, 'count', 1, BRAVE_LLM_CONTEXT_MAX_COUNT)
  const requestsPerSecond = normalizePositiveInt(
    raw.requestsPerSecond === undefined ? BRAVE_DEFAULT_RPS : raw.requestsPerSecond,
    'requestsPerSecond',
    1,
    1000,
  )
  const extraSnippets = raw.extraSnippets === undefined ? true : Boolean(raw.extraSnippets)
  const country = normalizeOptionalString(raw.country, 'country')
  const searchLang = normalizeOptionalString(raw.searchLang, 'searchLang')
  const safesearch = normalizeOptionalEnum(raw.safesearch, 'safesearch', ['off', 'moderate', 'strict'])
  const enableLlmContext = raw.enableLlmContext === undefined ? true : Boolean(raw.enableLlmContext)

  return {
    baseURL,
    apiKeyEnv,
    fallbackApiKeyEnv,
    apiKeyFile,
    count,
    requestsPerSecond,
    extraSnippets,
    country,
    searchLang,
    safesearch,
    enableLlmContext,
  }
}

/**
 * Strip HTML tags, decode common HTML entities, and collapse whitespace.
 * @param {unknown} input
 * @returns {string}
 */
export function cleanText(input) {
  if (typeof input !== 'string' || input.length === 0) return ''
  const stripped = input
    .replace(/<[^>]+>/gu, ' ')
    .replace(/&#x([0-9a-fA-F]+);/gu, (_, hex) => safeFromCodePoint(Number.parseInt(hex, 16)))
    .replace(/&#([0-9]+);/gu, (_, dec) => safeFromCodePoint(Number.parseInt(dec, 10)))
    .replace(/&(amp|lt|gt|quot|apos|nbsp);/gu, (_, entity) => {
      switch (entity) {
        case 'amp': return '&'
        case 'lt': return '<'
        case 'gt': return '>'
        case 'quot': return '"'
        case 'apos': return '\''
        case 'nbsp': return ' '
        default: return `&${entity};`
      }
    })
  return stripped.replace(/\s+/gu, ' ').trim()
}

/**
 * Map a Brave `/res/v1/web/search` JSON response into `WebSearchResult`.
 * @param {unknown} payload
 * @returns {{ sources: Array<{ url: string; title?: string; snippet?: string; summary?: string; publishedAt?: string }>; truncated: boolean }}
 */
export function mapWebSearchResponse(payload) {
  if (!isRecord(payload)) {
    throw makeWebError('Brave Web Search returned a non-object JSON payload', 'WEB_PROVIDER_ERROR')
  }
  const web = payload.web
  if (web === undefined) {
    return { sources: [], truncated: false }
  }
  if (!isRecord(web) || !Array.isArray(web.results)) {
    throw makeWebError('Brave Web Search returned an invalid web.results payload', 'WEB_PROVIDER_ERROR')
  }

  const sources = []
  for (const item of web.results) {
    if (!isRecord(item) || typeof item.url !== 'string' || item.url.length === 0) continue
    const title = cleanText(item.title)
    const description = cleanText(item.description)
    const extras = Array.isArray(item.extra_snippets)
      ? item.extra_snippets.map(cleanText).filter(text => text.length > 0 && text !== description)
      : []
    const summaryParts = description.length > 0 ? [description, ...extras] : extras
    const summary = extras.length > 0 ? summaryParts.join(' ') : ''
    const publishedAt = typeof item.page_age === 'string' && item.page_age.trim().length > 0
      ? item.page_age.trim()
      : undefined

    /** @type {{ url: string; title?: string; snippet?: string; summary?: string; publishedAt?: string }} */
    const source = { url: item.url }
    if (title.length > 0) source.title = title
    if (description.length > 0) source.snippet = description
    if (summary.length > 0) source.summary = summary
    if (publishedAt !== undefined) source.publishedAt = publishedAt
    sources.push(source)
  }

  return { sources, truncated: false }
}

/**
 * Map a Brave `/res/v1/llm/context` JSON response into `WebSearchResult`.
 * @param {unknown} payload
 * @returns {{ sources: Array<{ url: string; title?: string; snippet?: string; summary?: string; publishedAt?: string }>; truncated: boolean }}
 */
export function mapLlmContextResponse(payload) {
  if (!isRecord(payload)) {
    throw makeWebError('Brave LLM Context returned a non-object JSON payload', 'WEB_PROVIDER_ERROR')
  }
  const grounding = payload.grounding
  if (grounding === undefined) {
    return { sources: [], truncated: false }
  }
  if (!isRecord(grounding)) {
    throw makeWebError('Brave LLM Context returned an invalid grounding payload', 'WEB_PROVIDER_ERROR')
  }
  const generic = grounding.generic
  if (generic === undefined) {
    return { sources: [], truncated: false }
  }
  if (!Array.isArray(generic)) {
    throw makeWebError('Brave LLM Context returned an invalid grounding.generic payload', 'WEB_PROVIDER_ERROR')
  }
  const sourceMeta = isRecord(payload.sources) ? payload.sources : undefined

  const sources = []
  for (const item of generic) {
    if (!isRecord(item) || typeof item.url !== 'string' || item.url.length === 0) continue
    const title = cleanText(item.title)
    const snippets = Array.isArray(item.snippets)
      ? item.snippets.map(cleanText).filter(text => text.length > 0)
      : []
    const summary = snippets.join(' ')
    const cardSnippet = snippets[0] !== undefined ? truncateText(snippets[0], CARD_SNIPPET_MAX_CHARS) : ''
    const publishedAt = extractLlmContextPublishedAt(sourceMeta?.[item.url])

    /** @type {{ url: string; title?: string; snippet?: string; summary?: string; publishedAt?: string }} */
    const source = { url: item.url }
    if (title.length > 0) source.title = title
    if (cardSnippet.length > 0) source.snippet = cardSnippet
    if (summary.length > 0) source.summary = summary
    if (publishedAt !== undefined) source.publishedAt = publishedAt
    sources.push(source)
  }

  return { sources, truncated: false }
}

/**
 * Shared sliding-window rate limiter (monotonic clock, abort-safe).
 */
export class RateLimiter {
  /** @param {number} requestsPerSecond */
  constructor(requestsPerSecond) {
    this.limit = requestsPerSecond
    /** @type {number[]} */
    this.starts = []
  }

  /** @param {AbortSignal} [signal] */
  async wait(signal) {
    for (;;) {
      if (signal?.aborted === true) throw makeAbortedError(signal)
      const now = performance.now()
      while (this.starts.length > 0 && this.starts[0] < now - 1000) {
        this.starts.shift()
      }
      if (this.starts.length < this.limit) {
        this.starts.push(now)
        return
      }
      const waitMs = Math.max(1, Math.ceil(this.starts[0] + 1001 - now))
      await abortableDelay(waitMs, signal)
    }
  }
}

/**
 * Create a per-operation API key resolver that never caches secrets across calls.
 * @param {object} deps
 * @param {{ get?: (key: string) => any }} [deps.ctx]
 * @param {ReturnType<typeof parseConfig>} deps.config
 * @param {NodeJS.ProcessEnv} [deps.env]
 * @param {(path: string, encoding: 'utf8') => Promise<string>} [deps.readTextFile]
 */
export function createKeyResolver({ ctx, config, env = process.env, readTextFile = readFile }) {
  const refs = [config.apiKeyEnv, config.fallbackApiKeyEnv].filter(
    (ref, idx, list) => ref !== undefined && list.indexOf(ref) === idx,
  )

  return async function resolveApiKey() {
    const credentials = typeof ctx?.get === 'function' ? ctx.get('credentials') : undefined
    for (const ref of refs) {
      let raw
      if (credentials !== undefined && typeof credentials.resolve === 'function') {
        const hit = await credentials.resolve(ref)
        raw = hit?.value
      } else {
        raw = env[ref]
      }
      const normalized = normalizeApiKey(raw, `credential ${JSON.stringify(ref)}`)
      if (normalized !== undefined) return normalized
    }

    if (config.apiKeyFile !== undefined) {
      try {
        const raw = await readTextFile(config.apiKeyFile, 'utf8')
        const normalized = normalizeApiKey(raw, `key file ${JSON.stringify(config.apiKeyFile)}`)
        if (normalized !== undefined) return normalized
      } catch (error) {
        if (isNotFoundError(error)) return undefined
        throw makeWebError(
          `Failed to read Brave API key file ${JSON.stringify(config.apiKeyFile)}: ${errorMessage(error)}`,
          'WEB_PROVIDER_ERROR',
          error,
        )
      }
    }

    return undefined
  }
}

/**
 * Build a Brave Search provider for either the Web Search or LLM Context endpoint.
 * @param {object} options
 * @param {'web' | 'llm-context'} options.mode
 * @param {ReturnType<typeof parseConfig>} options.config
 * @param {() => Promise<string | undefined>} options.resolveApiKey
 * @param {RateLimiter} options.limiter
 * @param {typeof globalThis.fetch} [options.fetchImpl]
 */
export function createBraveProvider({ mode, config, resolveApiKey, limiter, fetchImpl = globalThis.fetch }) {
  const isLlmContext = mode === 'llm-context'
  const id = isLlmContext ? BRAVE_LLM_CONTEXT_PROVIDER_ID : BRAVE_WEB_SEARCH_PROVIDER_ID
  const title = isLlmContext ? 'Brave LLM Context' : 'Brave Web Search'
  const description = isLlmContext
    ? {
        en: 'Brave Search LLM Context API (/res/v1/llm/context): returns pre-extracted page grounding chunks from Brave\'s independent index.',
      }
    : {
        en: 'Brave Web Search API (/res/v1/web/search): fast keyword search with extra snippets on Brave\'s independent index; pairs cleanly with Direct fetch.',
      }

  const endpointPath = isLlmContext ? '/llm/context' : '/web/search'
  const maxEndpointCount = isLlmContext ? BRAVE_LLM_CONTEXT_MAX_COUNT : BRAVE_WEB_MAX_COUNT
  const mapResponse = isLlmContext ? mapLlmContextResponse : mapWebSearchResponse

  const hasCredentialSource = config.apiKeyEnv !== undefined
    || config.fallbackApiKeyEnv !== undefined
    || config.apiKeyFile !== undefined

  return {
    id,
    title,
    description,
    available() {
      return hasCredentialSource
    },
    async ready() {
      try {
        const key = await resolveApiKey()
        return key !== undefined
      } catch {
        return false
      }
    },
    /**
     * @param {{ query: string; maxResults?: number }} request
     * @param {AbortSignal} [signal]
     */
    async search(request, signal) {
      if (signal?.aborted === true) throw makeAbortedError(signal)
      const apiKey = await resolveApiKey()
      if (apiKey === undefined) {
        const hint = config.apiKeyFile !== undefined
          ? `Configure ${config.apiKeyEnv ?? 'BRAVE_API_KEY'} or ensure ${config.apiKeyFile} is readable.`
          : `Set ${config.apiKeyEnv ?? 'BRAVE_API_KEY'} in dsh credentials or the environment.`
        throw makeWebError(`Brave Search API key is not configured. ${hint}`, 'WEB_PROVIDER_CREDENTIAL_MISSING')
      }

      await limiter.wait(signal)
      if (signal?.aborted === true) throw makeAbortedError(signal)

      const requestedCount = typeof request.maxResults === 'number' && Number.isFinite(request.maxResults) && request.maxResults > 0
        ? Math.min(config.count, Math.floor(request.maxResults))
        : config.count
      const count = Math.max(1, Math.min(maxEndpointCount, requestedCount))

      const url = new URL(`${config.baseURL}${endpointPath}`)
      url.searchParams.set('q', request.query)
      url.searchParams.set('count', String(count))
      if (!isLlmContext && config.extraSnippets) {
        url.searchParams.set('extra_snippets', 'true')
      }
      if (config.country !== undefined) url.searchParams.set('country', config.country)
      if (config.searchLang !== undefined) url.searchParams.set('search_lang', config.searchLang)
      if (!isLlmContext && config.safesearch !== undefined) url.searchParams.set('safesearch', config.safesearch)

      let response
      try {
        response = await fetchImpl(url, {
          method: 'GET',
          redirect: 'error',
          headers: {
            'accept': 'application/json',
            'x-subscription-token': apiKey,
            'user-agent': USER_AGENT,
          },
          ...(signal !== undefined ? { signal } : {}),
        })
      } catch (error) {
        if (signal?.aborted === true || isAbortError(error)) throw makeAbortedError(signal, error)
        throw makeWebError(`Brave Search request failed: ${errorMessage(error)}`, 'WEB_PROVIDER_ERROR', error)
      }

      if (!response.ok) {
        const detail = await readErrorDetail(response, signal)
        const base = `Brave Search API error (HTTP ${response.status})`
        const msg = detail !== undefined ? `${base}: ${detail}` : base
        throw makeWebError(msg, 'WEB_PROVIDER_ERROR')
      }

      let payload
      try {
        payload = await response.json()
      } catch (error) {
        if (signal?.aborted === true || isAbortError(error)) throw makeAbortedError(signal, error)
        throw makeWebError(`Brave Search returned invalid JSON: ${errorMessage(error)}`, 'WEB_PROVIDER_ERROR', error)
      }

      if (signal?.aborted === true) throw makeAbortedError(signal)
      return mapResponse(payload)
    },
  }
}

/**
 * Cordis plugin entry point.
 * @param {{ web: { registerSearchProvider: (provider: any) => () => void }; get?: (key: string) => any }} ctx
 * @param {Record<string, unknown>} [rawConfig]
 */
export function apply(ctx, rawConfig) {
  const config = parseConfig(rawConfig)
  const resolveApiKey = createKeyResolver({ ctx, config })
  const limiter = new RateLimiter(config.requestsPerSecond)

  ctx.web.registerSearchProvider(createBraveProvider({
    mode: 'web',
    config,
    resolveApiKey,
    limiter,
  }))

  if (config.enableLlmContext) {
    ctx.web.registerSearchProvider(createBraveProvider({
      mode: 'llm-context',
      config,
      resolveApiKey,
      limiter,
    }))
  }
}

/** @param {Response} response @param {AbortSignal | undefined} signal */
async function readErrorDetail(response, signal) {
  try {
    const body = await response.json()
    if (isRecord(body)) {
      if (isRecord(body.error)) {
        const detail = body.error.detail ?? body.error.message ?? body.error.code
        if (typeof detail === 'string' && detail.trim().length > 0) return detail.trim()
      }
      if (typeof body.message === 'string' && body.message.trim().length > 0) {
        return body.message.trim()
      }
    }
  } catch (error) {
    if (signal?.aborted === true || isAbortError(error)) throw makeAbortedError(signal, error)
  }
  return undefined
}

/** @param {unknown} raw @param {string} sourceLabel */
function normalizeApiKey(raw, sourceLabel) {
  if (typeof raw !== 'string') return undefined
  const trimmed = raw.trim()
  if (trimmed.length === 0) return undefined
  if (HEADER_CONTROL_RE.test(trimmed)) {
    throw makeWebError(`Brave API key from ${sourceLabel} contains invalid header characters`, 'WEB_PROVIDER_MISCONFIGURED')
  }
  return trimmed
}

/** @param {unknown} value */
function normalizeBaseURL(value) {
  if (typeof value !== 'string' || value.trim().length === 0) {
    throw new TypeError('web-search-brave: baseURL must be a non-empty HTTP(S) URL')
  }
  const parsed = new URL(value.trim())
  if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
    throw new TypeError(`web-search-brave: baseURL must use http(s), got ${parsed.protocol}`)
  }
  if (parsed.username !== '' || parsed.password !== '') {
    throw new TypeError('web-search-brave: baseURL must not embed credentials')
  }
  return value.trim().replace(/\/+$/u, '')
}

/** @param {unknown} value @param {string} field */
function normalizeOptionalEnvName(value, field) {
  if (value === undefined || value === null || value === '') return undefined
  if (typeof value !== 'string' || !POSIX_ENV_RE.test(value)) {
    throw new TypeError(`web-search-brave: ${field} must be a valid POSIX environment variable name`)
  }
  return value
}

/** @param {unknown} value @param {string} field */
function normalizeOptionalString(value, field) {
  if (value === undefined || value === null || value === '') return undefined
  if (typeof value !== 'string') {
    throw new TypeError(`web-search-brave: ${field} must be a string`)
  }
  const trimmed = value.trim()
  return trimmed.length > 0 ? trimmed : undefined
}

/** @param {unknown} value @param {string} field @param {string[]} allowed */
function normalizeOptionalEnum(value, field, allowed) {
  const str = normalizeOptionalString(value, field)
  if (str === undefined) return undefined
  if (!allowed.includes(str)) {
    throw new TypeError(`web-search-brave: ${field} must be one of ${allowed.join(', ')}`)
  }
  return str
}

/** @param {unknown} value @param {string} field @param {number} min @param {number} max */
function normalizePositiveInt(value, field, min, max) {
  if (typeof value !== 'number' || !Number.isInteger(value) || value < min || value > max) {
    throw new TypeError(`web-search-brave: ${field} must be an integer between ${min} and ${max}`)
  }
  return value
}

/** @param {unknown} meta */
function extractLlmContextPublishedAt(meta) {
  if (!isRecord(meta)) return undefined
  if (typeof meta.page_age === 'string' && meta.page_age.trim().length > 0) return meta.page_age.trim()
  if (Array.isArray(meta.age) && typeof meta.age[1] === 'string' && meta.age[1].trim().length > 0) {
    return meta.age[1].trim()
  }
  if (typeof meta.age === 'string' && meta.age.trim().length > 0) return meta.age.trim()
  return undefined
}

/** @param {string} text @param {number} maxChars */
function truncateText(text, maxChars) {
  if (text.length <= maxChars) return text
  return `${Array.from(text).slice(0, maxChars - 1).join('').trimEnd()}…`
}

/** @param {number} codePoint */
function safeFromCodePoint(codePoint) {
  if (!Number.isInteger(codePoint) || codePoint < 0 || codePoint > 0x10ffff) return ''
  try {
    return String.fromCodePoint(codePoint)
  } catch {
    return ''
  }
}

/** @param {AbortSignal | undefined} signal @param {unknown} [fallback] */
function makeAbortedError(signal, fallback) {
  return makeWebError('Brave Search request aborted', 'WEB_ABORTED', signal?.aborted === true ? signal.reason : fallback)
}

/** @param {unknown} error */
function isAbortError(error) {
  return error instanceof DOMException && error.name === 'AbortError'
}

/** @param {unknown} error */
function isNotFoundError(error) {
  return isRecord(error) && (error.code === 'ENOENT' || error.code === 'ENOTDIR')
}

/** @param {number} ms @param {AbortSignal | undefined} signal */
function abortableDelay(ms, signal) {
  return new Promise((resolve) => {
    const onAbort = () => {
      clearTimeout(timer)
      resolve()
    }
    const timer = setTimeout(() => {
      signal?.removeEventListener('abort', onAbort)
      resolve()
    }, ms)
    signal?.addEventListener('abort', onAbort, { once: true })
  })
}

/** @param {unknown} value @returns {value is Record<string, any>} */
function isRecord(value) {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

/** @param {unknown} error */
function errorMessage(error) {
  if (error instanceof Error) return error.message
  return String(error)
}
