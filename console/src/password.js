// Only for setting a password. Existing accounts must still be able to sign in.
export const passwordHint = '至少 8 个字符'

export function newPasswordError(value) {
  if (!value.trim() || Array.from(value).length < 8 || new TextEncoder().encode(value).length > 128) {
    return '密码至少 8 个字符，最多 128 字节，不能全为空格'
  }
  return ''
}
