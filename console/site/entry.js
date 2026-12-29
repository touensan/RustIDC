// Run before styles, including when arriving from the console.
try {
  const scheme=localStorage.getItem('rustidc-appearance')
  document.documentElement.setAttribute('theme-mode',scheme==='dark'?'dark':'light')
  for(const key of ['rustidc-guest-1','rustidc-service-v1','rustidc.checkout'])sessionStorage.removeItem(key)
} catch {}
// Existing bookmarks, payment returns and QQ callbacks use /#/... .
function openConsole(){
  if(location.pathname==='/' && location.hash.startsWith('#/'))location.replace('/console/'+location.search+location.hash)
}
openConsole()
window.addEventListener('hashchange',openConsole)
