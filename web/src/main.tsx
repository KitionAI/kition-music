import { createRoot } from 'react-dom/client'
import { connectHost, createKitStrings, defineKitUi } from '@kition/base/editor'
import '@kition/base/editor/styles.css'
import './app.css'
import { App } from './App'
import { viewMenu } from './menus'
import { CATALOGS, phrasesFor } from './strings'
import { PANELS } from './view/view'
import manifest from '../../kit.json'

/** Every element this editor draws besides engine commands (Kit UI protocol section 9). */
const KIT_UI = defineKitUi({ menus: viewMenu(createKitStrings(CATALOGS, 'en-US')), tools: [], panels: PANELS.map((panel) => ({ id: `panel:${panel}`, label: `panel.${panel}` })), tabs: [], groups: [], controls: [] })

const root = createRoot(document.getElementById('root')!)

// Opened outside a host, the page says where it belongs instead of waiting forever.
const alone = window.setTimeout(() => {
  const t = createKitStrings(CATALOGS, navigator.language)
  root.render(<div className="kui-alone">{t('noHost')}</div>)
}, 3000)

void connectHost({
  id: manifest.id,
  version: manifest.version,
  capabilities: ['ai', 'kdm-state'],
  ui: KIT_UI,
  brand: manifest.ui.brand,
  display: manifest.ui.display,
  exports: manifest.exports,
  exportData: manifest.agent.export.data,
  agent: manifest.agent,
}).then((host) => {
  window.clearTimeout(alone)
  // No StrictMode: its doubled effects would open the document twice, in two engine workers.
  root.render(<App host={host} phrase={phrasesFor(host.init.locale)} />)
})
