export const states={running:'运行中',suspended:'已暂停',isolated:'已隔离',creating:'开通中',deleting:'删除中',deleted:'已删除',purging:'清理中，已停止续期',retiring:'清理中，已停止续期',attention:'清理待核对，已停止续期'}
const ops={create:'开通',configure:'更新配置',suspend:'暂停',resume:'恢复',isolate:'隔离',purge:'清盘',upload:'文件上传',publish:'整站发布',part:'分片上传',rollback:'版本回退'}
const results={ready:'等待节点',sent:'处理中',done:'完成',failed:'失败',verify:'等待运行确认',unknown:'结果待核对，操作已冻结',retried:'重试中'}
export function taskLabel(task){
 if(!task)return '暂无任务'
 const [op,state]=task.split('/')
 return (ops[op]||'节点任务')+' · '+(results[state]||'待核对')
}
