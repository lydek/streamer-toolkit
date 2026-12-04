/** Toast rules: every toast dismisses itself, so none is left on screen mid-stream; failures and warnings stay longer. */
export const successToast = (summary: string) => ({ severity: 'success' as const, summary, life: 3000 })
export const errorToast = (summary: string) => ({ severity: 'error' as const, summary, life: 8000 })
export const infoToast = (summary: string) => ({ severity: 'info' as const, summary, life: 5000 })
export const warnToast = (summary: string) => ({ severity: 'warn' as const, summary, life: 8000 })
