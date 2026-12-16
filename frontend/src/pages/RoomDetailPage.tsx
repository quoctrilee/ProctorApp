import DashboardHeader from '@/components/dashboard/DashboardHeader'
import RoomDetail from '@/components/exam-room/RoomDetail'
import { AppSidebar } from '@/components/sidebar/app-sidebar'
import { SidebarProvider } from '@/components/ui/sidebar'

const RoomDetailPage = () => {
  return (
    <SidebarProvider>
      <div className="flex min-h-screen w-full">
        <AppSidebar/>
        <main className="min-w-0 flex-1 bg-slate-50/80">
          <DashboardHeader/>
           <div className="mx-auto max-w-[1500px] p-4 sm:p-6 xl:p-8">
            <RoomDetail/>
          </div>
        </main>
      </div>
    </SidebarProvider>
  )
}

export default RoomDetailPage
