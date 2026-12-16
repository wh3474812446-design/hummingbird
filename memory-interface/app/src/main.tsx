import { createRoot } from 'react-dom/client'
import { Desktop } from './Desktop'
import './app.css'

export const root = createRoot(document.getElementById('desk')!)
root.render(<Desktop />)
