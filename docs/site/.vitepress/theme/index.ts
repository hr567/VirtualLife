import DefaultTheme from 'vitepress/theme'
import { h } from 'vue'
import Home from './Home.vue'
import Archive from './Archive.vue'
import Catalog from './Catalog.vue'
import ResourceDetail from './ResourceDetail.vue'
import Lightbox from './Lightbox.vue'
import './style.css'

export default {
  extends: DefaultTheme,
  Layout:()=>h(DefaultTheme.Layout,null,{'layout-bottom':()=>h(Lightbox)}),
  enhanceApp({app}) {
    for(const [name,component] of Object.entries({Home,Archive,Catalog,ResourceDetail}))app.component(name,component)
  }
}
