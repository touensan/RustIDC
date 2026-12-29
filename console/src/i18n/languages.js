export const languages = [
  ['zh','zh-CN','cn','简体中文','选择语言'],
  ['hk','zh-HK','hk','繁體中文','選擇語言'],
  ['en','en','us','English','Choose language'],
  ['ko','ko','kr','한국어','언어 선택'],
  ['jp','ja','jp','日本語','言語を選択'],
  ['fr','fr','fr','Français','Choisir la langue'],
  ['it','it','it','Italiano','Seleziona lingua'],
  ['de','de','de','Deutsch','Sprache auswählen'],
  ['ru','ru','ru','Русский','Выберите язык'],
  ['vi','vi','vn','Tiếng Việt','Chọn ngôn ngữ'],
].map(([key,tag,flag,label,title]) => ({key,tag,flag,label,title,path:key==='zh'?'/console/':'/'+key+'/'}))
export const fromPath = path => languages.find(l=>l.path===path.replace(/index\.html$/,'')) || languages[0]
