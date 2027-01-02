import { initializeLanguage, localOptions } from './i18n'
import LanguageMenu from './i18n/LanguageMenu.vue'
import { computed, createApp, defineComponent, h } from 'vue'
import {
  Layout,
  Aside,
  Header,
  Content,
  Menu,
  MenuItem,
  Submenu,
  Button,
  Tag,
  Input,
  Textarea,
  Radio,
  RadioButton,
  RadioGroup,
  Select,
  Dialog,
  Switch,
  Progress,
  Pagination,
  Checkbox,
  Loading,
} from 'tdesign-vue-next'
import {
  CartIcon as CartGlyph,
  CartAddIcon as CartAddGlyph,
  SunnyIcon as SunnyGlyph,
  MoonIcon as MoonGlyph,
  SettingIcon as SettingGlyph,
  TerminalIcon as TerminalGlyph,
  LogoWindowsIcon as LogoWindowsGlyph,
  ArrowLeftIcon as ArrowLeftGlyph,
  MinusIcon as MinusGlyph,
  DownloadIcon as DownloadGlyph,
  BuildingIcon as BuildingGlyph,
  DashboardIcon as DashboardGlyph,
  LayersIcon as LayersGlyph,
  ServerIcon as ServerGlyph,
  DesktopIcon as DesktopGlyph,
  InternetIcon as InternetGlyph,
  AppIcon as AppGlyph,
  EarthIcon as EarthGlyph,
  CertificateIcon as CertificateGlyph,
  ShareIcon as ShareGlyph,
  GamepadIcon as GamepadGlyph,
  HardDiskStorageIcon as HardDiskStorageGlyph,
  WalletIcon as WalletGlyph,
  ServiceIcon as ServiceGlyph,
  HistoryIcon as HistoryGlyph,
  NotificationIcon as NotificationGlyph,
  UserCircleIcon as UserCircleGlyph,
  ChevronDownIcon as ChevronDownGlyph,
  ChevronRightIcon as ChevronRightGlyph,
  ChevronLeftIcon as ChevronLeftGlyph,
  RefreshIcon as RefreshGlyph,
  SearchIcon as SearchGlyph,
  MenuFoldIcon as MenuFoldGlyph,
  MenuUnfoldIcon as MenuUnfoldGlyph,
  ViewListIcon as ViewListGlyph,
  AddIcon as AddGlyph,
  CopyIcon as CopyGlyph,
  TimeIcon as TimeGlyph,
  CheckCircleIcon as CheckCircleGlyph,
  InfoCircleIcon as InfoCircleGlyph,
  FileIcon as FileGlyph,
  FilePasteIcon as FilePasteGlyph,
  LockOnIcon as LockOnGlyph,
  EditIcon as EditGlyph,
  ChartLineIcon as ChartLineGlyph,
  SecuredIcon as SecuredGlyph,
  BrowseIcon as BrowseGlyph,
  BrowseOffIcon as BrowseOffGlyph,
  CheckIcon as CheckGlyph,
  FolderIcon as FolderGlyph,
  GridViewIcon as GridViewGlyph,
  FileSafetyIcon as FileSafetyGlyph,
} from 'tdesign-icons-vue-next'
import 'tdesign-vue-next/es/style/index.css'
import App from './App.vue'
import './brand.css'
import './theme.css'
import './overview.css'
import './commerce.css'
import './account.css'
import './layout.css'
import './i18n/layout.css'
import './soft.css'
import './views.css'
import ViewSwitch from './ViewSwitch.vue'
const glyphs = {
  Cart: CartGlyph,
  CartAdd: CartAddGlyph,
  Sunny: SunnyGlyph,
  Moon: MoonGlyph,
  Setting: SettingGlyph,
  Terminal: TerminalGlyph,
  LogoWindows: LogoWindowsGlyph,
  ArrowLeft: ArrowLeftGlyph,
  Minus: MinusGlyph,
  Download: DownloadGlyph,
  Building: BuildingGlyph,
  Dashboard: DashboardGlyph,
  Layers: LayersGlyph,
  Server: ServerGlyph,
  Desktop: DesktopGlyph,
  Internet: InternetGlyph,
  App: AppGlyph,
  Earth: EarthGlyph,
  Certificate: CertificateGlyph,
  Share: ShareGlyph,
  Gamepad: GamepadGlyph,
  HardDiskStorage: HardDiskStorageGlyph,
  Wallet: WalletGlyph,
  Service: ServiceGlyph,
  History: HistoryGlyph,
  Notification: NotificationGlyph,
  UserCircle: UserCircleGlyph,
  ChevronDown: ChevronDownGlyph,
  ChevronRight: ChevronRightGlyph,
  ChevronLeft: ChevronLeftGlyph,
  Refresh: RefreshGlyph,
  Search: SearchGlyph,
  MenuFold: MenuFoldGlyph,
  MenuUnfold: MenuUnfoldGlyph,
  ViewList: ViewListGlyph,
  Add: AddGlyph,
  Copy: CopyGlyph,
  Time: TimeGlyph,
  CheckCircle: CheckCircleGlyph,
  InfoCircle: InfoCircleGlyph,
  File: FileGlyph,
  FilePaste: FilePasteGlyph,
  LockOn: LockOnGlyph,
  Edit: EditGlyph,
  ChartLine: ChartLineGlyph,
  Secured: SecuredGlyph,
  Browse: BrowseGlyph,
  BrowseOff: BrowseOffGlyph,
  Check: CheckGlyph,
  Folder: FolderGlyph,
  GridView: GridViewGlyph,
  FileSafety: FileSafetyGlyph,
}
const app = createApp(App)
// TDesign renders the selected label as an input value, outside text nodes.
// Localize option labels before render. Never rewrite a model or typed value.
const LocalSelect = defineComponent({
  inheritAttrs: false,
  props: { options: Array },
  setup(props, { attrs, slots }) {
    const options = computed(() => localOptions(props.options))
    return () => h(Select, { ...attrs, options: options.value }, slots)
  },
})
for (const [name, component] of Object.entries({
  Layout,
  Aside,
  Header,
  Content,
  Menu,
  MenuItem,
  Submenu,
  Button,
  Tag,
  Input,
  Textarea,
  Radio,
  RadioButton,
  RadioGroup,
  Select: LocalSelect,
  Dialog,
  Switch,
  Progress,
  Pagination,
  Checkbox,
  Loading,
})) {
  app.component('T' + name, component)
}
app.component('Glyph', { props: ['n'], setup: (props) => () => h(glyphs[props.n] || glyphs.App) })
app.component('LanguageMenu', LanguageMenu)
app.component('ViewSwitch', ViewSwitch)
initializeLanguage().finally(()=>app.mount('#app'))

// Safari can ignore maximum-scale. Leave normal scrolling, taps and mouse zoom alone.
if (navigator.maxTouchPoints) {
  const preventScale = event => {
    if (event.cancelable && (event.type === 'gesturestart' || event.touches?.length > 1)) event.preventDefault()
  }
  document.addEventListener('gesturestart', preventScale, {passive:false})
  document.addEventListener('touchmove', preventScale, {passive:false})
}
