import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { App } from './App'
import './styles/base.css'
import './styles/library.css'
import './styles/forms.css'
import './styles/detail.css'

const status = new QueryClient({ defaultOptions: { queries: { retry: false } } })

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={status}>
      <App />
    </QueryClientProvider>
  </StrictMode>,
)
