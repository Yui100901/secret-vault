import { invoke } from '@tauri-apps/api/core'
import { zhCN } from './i18n/zh-CN'

export type Mode = 'manual' | 'nameAsc' | 'updatedDesc'
export type View = 'all' | 'favorites'
export type Format = 'encrypted' | 'json' | 'csv'
export type Status = 'empty' | 'locked' | 'open'
export interface DeviceStatus {
  platform: 'android' | 'macos' | 'windows' | 'linux'
  availability: 'available' | 'notEnrolled' | 'unsupported' | 'unavailable'
  enabled: boolean
  blocked: boolean
  failures: number
}
export interface TotpReview {
  token: string | null
  issuer: string
  account: string
  algorithm: string
  digits: number
  period: number
}
export interface LoginLink { provider: string; accountId: string | null }
export interface Grant { token: string; expiresAt: number; values: [string,string][]; usedBackups?: number[] }
export interface Draft {
  loginLinks: LoginLink[]
  removeBackups: number[]
  removeKeys: number[]
  clear: string[]
  fieldEdits: {label:string; value:string; sensitive:boolean; remove:boolean}[]
  name: string
  aliases: string[]
  urls: string[]
  username: string
  email: string
  phone: string
  note: string
  password: string
  keys: { label: string; value: string }[]
  totp: string
  backupCodes: string[]
  sensitiveNote: string
}
export interface Account extends Omit<Draft,'removeKeys'|'fieldEdits'|'clear'|'removeBackups'|'password'|'keys'|'totp'|'backupCodes'|'sensitiveNote'> {
  id: string
  hasPassword: boolean
  hasTotp: boolean
  hasSensitiveNote: boolean
  keyLabels: string[]
  backupCount: number
  fields: {label:string; value:string; sensitive:boolean}[]
  sensitiveFields: [number,string][]
  updatedAt: string
}
export interface Layout { allIds: string[]; favoriteIds: string[]; allMode: Mode; favoritesMode: Mode }
export interface BackgroundSettings { hidePassword: boolean; lockSeconds: number }
export interface State { version:string; entries: Account[]; layout: Layout; background: BackgroundSettings }

export interface ImportPreview {
  token:string
  mapping:string[]|null
  total:number
  added:number
  issues:{row:number;reason:'invalid'|'duplicate'|'conflict'|'sameId'; target:string|null; earlier:number|null}[]
}
export type ImportResult = ImportPreview | {state:State; added:number; skipped:number}
export type RestoreReview = { token:string; accounts:number }
export type ErrorCode = keyof typeof zhCN.errors

export class VaultError extends Error {
  constructor(readonly code: ErrorCode) {
    super(code)
  }
}

export function errorCode(error: unknown): ErrorCode {
  return error instanceof VaultError ? error.code : 'FAILED'
}

// A delayed picker or password check can reject after a new unlock.
let sessionEpoch = 0

async function call<T>(op:string, values:Record<string,unknown> = {}):Promise<T> {
  if (op === 'lock' || op === 'unlock' || op === 'unlockDevice' || op === 'create') sessionEpoch++
  const epoch = sessionEpoch
  try {
    return await invoke<T>('vault', { request: { op, ...values } })
  } catch (reason) {
    if (reason === 'LOCKED' && epoch === sessionEpoch) window.dispatchEvent(new Event('vault-locked'))
    if (typeof reason !== 'string') throw new VaultError('APP')
    throw new VaultError(Object.hasOwn(zhCN.errors, reason) ? reason as ErrorCode : 'LOCAL')
  }
}
export const api = {
  status: () => call<Status>('status'),
  deviceStatus: () => call<DeviceStatus>('deviceStatus'),
  unlockDevice: () => call<State>('unlockDevice'),
  enableDevice: (version:string, master:string) => call<void>('enableDevice', {version, master}),
  disableDevice: (version:string, master:string) => call<void>('disableDevice', {version, master}),
  create: (master:string) => call<State>('create',{ master }),
  unlock: (master:string) => call<State>('unlock',{ master }),
  setBackground: (version:string, master:string, settings:BackgroundSettings) =>
    call<void>('setBackground', {version, master, settings}),
  changeMaster: (version:string, master:string, password:string) => call<void>("changeMaster",{ version, master, password }),
  list: () => call<State>('list'),
  touch: () => call<void>('touch'),
  lock: () => call<void>('lock'),
  reviewTotp: (input:string, id?:string) => call<TotpReview>('reviewTotp', {input, id}),
  prepareCamera: (version:string) => call<void>('prepareCamera', {version}),
  scanCamera: (version:string) => call<TotpReview>('scanCamera', {version}),
  scanFrame: (version:string, width:number, height:number, luma:string) =>
    call<TotpReview | null>('scanFrame', {version, width, height, luma}),
  scanTotp: (version:string, id?:string) => call<TotpReview>('scanTotp', {version, id}),
  dismissTotp: (token:string) => call<void>('dismissTotp', {token}),
  save: (version:string, draft:Draft, id?:string, master?:string, totpToken?:string) =>
    call<State>('save',{ version, draft, id, master, totpToken }),
  remove: (version:string, id:string, master:string) => call<State>('remove',{ version, id, master }),
  favorite: (id:string, enabled:boolean) => call<State>('favorite',{ id, enabled }),
  order: (view:View, ids:string[]) => call<State>('order',{ view, ids }),
  sort: (view:View, mode:Mode) => call<State>('sort',{ view, mode }),
  reveal: (id:string, field:string, master:string) => call<Grant>('reveal',{ id, field, master }),
  conceal: () => call<void>('conceal'),
  copyVisible: (id:string, field:string, token:string) => call<void>('copyVisible',{ id, field, token }),
  openWebsite: (id:string, position:number) => call<void>('openWebsite',{ id, position }),
  copy: (id:string, field:string, master:string) => call<void>('copy',{ id, field, master }),
  totp: (id:string) => call<{ code:string; expiresAt:number }>('totp',{ id }),
  copyTotp: (id:string) => call<void>('copyTotp',{ id }),
  snapshot: (version:string) => call<void>('snapshot',{version}),
  prepareRestore: (version:string,master:string) => call<string>('prepareRestore',{version,master}),
  reviewRestore: (master:string,version?:string,permit?:string) => call<RestoreReview>('reviewRestore',{master,version,permit}),
  confirmRestore: (token:string,confirmed:boolean) => call<void>('confirmRestore',{token,confirmed}),
  cancelRestore: (token:string) => call<void>('cancelRestore',{token}),
  importFile: (version:string,password?:string) => call<ImportResult>('importFile',{version,password}),
  confirmImport: (token:string,mapping:string[]|null,keep:number[]) => call<ImportResult>('confirmImport',{token,mapping,keep}),
  dismissImport: (token:string) => call<void>('dismissImport',{token}),
  exportFile: (version:string, format:Format, master:string, ids:string[], password?:string) =>
    call<void>('exportFile',{ version, format, master, password, ids }),
}
