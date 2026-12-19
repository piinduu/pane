import { createPinia } from 'pinia'
import { createApp } from 'vue'
import '@/theme/index.css'
import '@/theme/menubar.css'
import MenuBar from './MenuBar.vue'

createApp(MenuBar).use(createPinia()).mount('#app')
