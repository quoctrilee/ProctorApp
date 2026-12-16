import { Router } from 'express'
import { createExamRoom, updateExamRoom, deleteExamRoom, startExamRoom, endExamRoom } from '../controllers/examRoomCRUD.js'
import { authorize } from '../middlewares/authorize.js'
import { getStats, getExamRooms, getExamRoom } from '../controllers/examRoomQuery.js'

const router = Router()
router.use(authorize('admin'))
router.post('/', createExamRoom)
router.put('/:id', updateExamRoom)
router.delete('/:id', deleteExamRoom)
router.patch('/:id/start', startExamRoom)
router.patch('/:id/end', endExamRoom)
router.get('/stats', getStats)
router.get('/', getExamRooms)
router.get('/:id', getExamRoom)
export default router
