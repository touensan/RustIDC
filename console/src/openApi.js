export const endpoints=[
 ['GET','wallet','只读','可用余额 balance、冻结余额 frozen，单位为分'],
 ['GET','offers','只读','可订购商品列表，含 id、名称和周期'],
 ['GET','orders','只读','本账户订单列表，含 id、status、amount 和 resourceIds'],
 ['GET','instances','只读','本账户实例，含 id、ip、expires、powerStatus 及 capabilities'],
 ['GET','instances/{id}','只读','单台实例详情。仅限当前账户所有的实例'],
 ['GET','exchange','只读','公开挂牌及本人参与的公开交易，不含定向 Push。购买时使用挂牌 id 及 ask（分）'],
 ['POST','instances/{id}/actions','电源','action 可选 sync、start、stop、reboot。返回操作 id，提交后用 sync 同步，再读取实例核对结果。','{"action":"sync"}'],
 ['POST','exchange/{id}/buy','消费','购买在售实例，ask 须等于挂牌价。成功返回 orderId，立即扣款过户。','{"ask":800,"confirmed":true}'],
 ['POST','instances/{id}/stock-renew','消费','仅限自有租期实例。before 为当前 expires，rate 为 stockRate（分）。余额续费 30 天，返回订单 id 和新 expires。','{"before":1800000000000,"rate":1000,"confirmed":true}']
]
export function curlExample(root,endpoint){
 const [verb,path,,,body]=endpoint
 const headers=['-H "Authorization: Bearer $IDC_TOKEN"']
 if(verb==='POST')headers.push("-H 'Content-Type: application/json'","-H 'X-RustIDC: 1'",'-H "Idempotency-Key: $REQUEST_ID"',"-d '"+body+"'")
 return ['curl -X '+verb+' "'+root+'/'+path+'"',...headers].join(' '+String.fromCharCode(92,10)+'  ')
}
