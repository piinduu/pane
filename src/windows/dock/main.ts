import { createPinia } from 'pinia'
import { createApp } from 'vue'
import '@/theme/index.css'
import AppDock from './AppDock.vue'

createApp(AppDock).use(createPinia()).mount('#app')
