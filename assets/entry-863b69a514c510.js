// Run before styles, including when arriving from the console.
try {
  const scheme=localStorage.getItem('rustidc-appearance')
  document.documentElement.setAttribute('theme-mode',scheme==='dark'?'dark':'light')
  for(const key of ['rustidc-guest-1','rustidc-service-v1','rustidc.checkout'])sessionStorage.removeItem(key)
} catch {}
// The logo's opening animation plays once per browser session.
try {
  if(!location.hash.startsWith('#/') && !sessionStorage.getItem('rustidc-logo-intro')){
    sessionStorage.setItem('rustidc-logo-intro','1')
    document.documentElement.classList.add('logoIntro')
  }
} catch {}
// Existing bookmarks, payment returns and QQ callbacks use /#/... .
function openConsole(){
  if(location.pathname==='/RustIDC/' && location.hash.startsWith('#/'))location.replace('/RustIDC/console/'+location.search+location.hash)
}
openConsole()
window.addEventListener('hashchange',openConsole)
