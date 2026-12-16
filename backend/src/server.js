import express from 'express'
import cors from 'cors'
import cookieParser from 'cookie-parser'
import { once } from 'node:events'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { connectDB } from './libs/data.js'
import authRoute from './routes/authRoute.js'
import { protectedRoute } from './middlewares/authMiddleware.js'
import userRouter from './routes/userRouter.js'
import examRoomRouter from './routes/examRoomRoute.js'
import { desktopRouter, expireInactiveSessions, teacherRouter } from './routes/tauriRoute.js'

const app = express()
const origins = new Set([
  process.env.CLIENT_URL || 'http://localhost:5173',
  ...(process.env.EXTRA_ORIGINS || '').split(',').map((origin) => origin.trim()).filter(Boolean),
])

app.use(cors({ origin: (origin, callback) => callback(null, !origin || origins.has(origin)), credentials: true }))
app.use(express.json({ limit: '256kb' }))
app.use(cookieParser())
app.use('/api/auth', authRoute)
app.get('/health', (_, res) => res.json({ status: 'ok' }))
app.use('/api/v1/teacher', protectedRoute, teacherRouter)
app.use('/api/v1', desktopRouter)
app.use('/api/user', protectedRoute, userRouter)
app.use('/api/exam-rooms', protectedRoute, examRoomRouter)
app.use((req, res) => res.status(404).json({ error: { code: 'NOT_FOUND', message: 'Không tìm thấy đường dẫn' } }))
app.use((error, req, res, next) => {
  if (res.headersSent) return next(error)
  const status = [400, 413].includes(error.status) ? error.status : 500
  if (status === 500) console.error(error.name ?? 'Backend error')
  res.status(status).json({ error: { code: status === 500 ? 'INTERNAL' : 'VALIDATION', message: status === 500 ? 'Lỗi hệ thống' : 'Dữ liệu yêu cầu không hợp lệ' } })
})

export async function startServer() {
  await connectDB()
  const host = process.env.HOST || '127.0.0.1'
  const port = Number(process.env.PORT || 5001)
  const server = app.listen(port, host)
  await once(server, 'listening')
  const expireSessions = () => expireInactiveSessions().catch((error) => {
    console.error('Could not expire Tauri sessions', error.name)
  })
  const expiryTimer = setInterval(expireSessions, 30_000).unref()
  server.once('close', () => clearInterval(expiryTimer))
  void expireSessions()
  console.log(`Dashboard API: http://${host}:${server.address().port}`)
  return server
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await startServer()
}
