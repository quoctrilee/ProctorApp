import DashboardHeader from '@/components/dashboard/DashboardHeader'
import TauriSessions from '@/components/dashboard/TauriSessions'
import { AppSidebar } from '@/components/sidebar/app-sidebar'
import { SidebarProvider } from '@/components/ui/sidebar'

const ExamHistoryPage = () => {
  return (
     <SidebarProvider>
      <div className="flex min-h-screen w-full">
        <AppSidebar/>
        <main className="min-w-0 flex-1">
          <DashboardHeader/>
           <div className="p-6">
            <TauriSessions finished />
          </div>
        </main>
      </div>
    </SidebarProvider>
  )
}

export default ExamHistoryPage
