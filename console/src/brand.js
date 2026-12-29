const name = document.querySelector('meta[name="application-name"]')?.content
export const siteName = name && name !== '__SITE_NAME__' ? name : 'RustIDC'
export const siteLogo = document.querySelector('link[rel="icon"]')?.href || '/site-logo'
