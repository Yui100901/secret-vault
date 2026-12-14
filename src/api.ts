import { invoke } from '@tauri-apps/api/core'

export type Mode = 'manual' | 'nameAsc' | 'updatedDesc'
export type View = 'all' | 'favorites'
export type Format = 'encrypted' | 'json' | 'csv'
export type Status = 'empty' | 'locked' | 'open'
export interface LoginLink { provider: string; accountId: string | null }
export interface Grant { token: string; expiresAt: number; values: [string,string][] }
export interface Draft {
  loginLinks: LoginLink[]
  removeBackups: number[]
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
export interface Account extends Omit<Draft,'removeBackups'|'password'|'keys'|'totp'|'backupCodes'|'sensitiveNote'> {
  id: string
  hasPassword: boolean
  hasTotp: boolean
  hasSensitiveNote: boolean
  keyLabels: string[]
  backupCount: number
  sensitiveFields: [number,string][]
  updatedAt: string
}
export interface Layout { allIds: string[]; favoriteIds: string[]; allMode: Mode; favoritesMode: Mode }
export interface State { entries: Account[]; layout: Layout }
const errors: Record<string,string> = {
  AUTH: '密码不正确或加密数据已损坏。',
  INVALID: '输入无效。请检查字段、网址、密钥格式和文件内容。',
  BROWSER: '无法打开网址，请检查系统默认浏览器。',
  EXPIRED: '查看权限已失效，请重新验证。',
  LOCKED: '密码本已锁定，请重新解锁。',
  CRYPTO: '加密操作失败。',
  CORRUPT: '数据校验失败。请保留原文件并检查备份。',
  STORAGE: '无法读写本地密码本，请检查磁盘空间和权限。',
  CONFLICT: '密码本已更改，请锁定并重新打开。',
  UNSUPPORTED: '暂不支持此文件格式或版本。',
  CANCELLED: '已取消',
  IO: '无法读写文件。导出时请选择尚不存在的新文件。',
}
async function call<T>(op:string, values:Record<string,unknown> = {}):Promise<T> {
  try {
    return await invoke<T>('vault', { request: { op, ...values } })
  } catch (reason) {
    if (reason === 'LOCKED') window.dispatchEvent(new Event('vault-locked'))
    throw new Error(typeof reason === 'string' ? errors[reason] ?? '本地操作失败。' : '请在 Secret Vault 应用中打开。')
  }
}
export const api = {
  status: () => call<Status>('status'),
  create: (master:string) => call<State>('create',{ master }),
  unlock: (master:string) => call<State>('unlock',{ master }),
  changeMaster: (master:string, password:string) => call<void>("changeMaster",{ master, password }),
  list: () => call<State>('list'),
  touch: () => call<void>('touch'),
  lock: () => call<void>('lock'),
  save: (draft:Draft, id?:string, master?:string) => call<State>('save',{ draft, id, master }),
  remove: (id:string, master:string) => call<State>('remove',{ id, master }),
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
  importFile: (password?:string) => call<{state:State; added:number; skipped:number}>('importFile',{ password }),
  exportFile: (format:Format, master:string, password?:string, ids?:string[]) =>
    call<void>('exportFile',{ format, master, password, ids }),
}
