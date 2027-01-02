// Only configurations cross the login boundary. Never import a visitor's
// balance, simulated orders, quoted prices or payment permission.
const key='rustidc.checkout'
export function saveIntent(items){
  try{
    sessionStorage.setItem(key,JSON.stringify({expires:Date.now()+1800000,items:items.map(
      ({offerId,version,options,quantity,name,ipCount,dataDisks,trafficPackGB,customerTrial,period})=>({offerId,version,options,quantity,name,ipCount,dataDisks,trafficPackGB,customerTrial,period})
    )}))

  }catch{throw Error('无法保存配置，请允许浏览器存储后重试')}
}
export function continueAfterLogin(c,items){
  saveIntent(items)
  c.go('login')
}
export function readIntent(){
  try{
    const pending=JSON.parse(sessionStorage.getItem(key))
    if(pending?.expires>Date.now() && Array.isArray(pending.items) && pending.items.length)return pending.items
  }catch{}
  return []
}
export function clearIntent(){try{sessionStorage.removeItem(key)}catch{}}
