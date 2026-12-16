import DashboardHeader from '@/components/dashboard/DashboardHeader'

import ExamRoom from '@/components/exam-room/examRoom'

import { AppSidebar } from '@/components/sidebar/app-sidebar'
import { SidebarProvider } from '@/components/ui/sidebar'

const ExamRoomPage = () => {
  return (
     <SidebarProvider>
      <div className="flex min-h-screen w-full">
        <AppSidebar/>
        <main className="min-w-0 flex-1 bg-slate-50/80">
          <DashboardHeader/>
           <div className="mx-auto max-w-[1500px] p-4 sm:p-6 xl:p-8">
            <ExamRoom/>
          </div>
        </main>
      </div>
    </SidebarProvider>
  )
}

export default ExamRoomPage
