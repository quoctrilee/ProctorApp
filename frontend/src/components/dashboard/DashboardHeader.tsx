import { SidebarTrigger } from '@/components/ui/sidebar'
import { useAuthStore } from "@/stores/useAuthStore"
import { Avatar, AvatarFallback } from "@/components/ui/avatar"

const DashboardHeader = () => {
  const { user } = useAuthStore()

  const fullName = user ? `${user.last_name} ${user.first_name}` : ''
  const initials = user ? `${user.last_name[0]}${user.first_name[0]}` : 'U'

  return (
    <div className="flex items-center justify-end gap-4 px-4 sm:px-6 py-3 border-b border-slate-200 bg-white">
      <SidebarTrigger className="mr-auto md:hidden" aria-label="Mở menu" />
      {/* User info */}
      <div className="flex items-center gap-3">
        <Avatar>
          <AvatarFallback className="bg-primary text-white">
            {initials}
          </AvatarFallback>
        </Avatar>
        <div className="text-sm">
          <p className="font-semibold ">{fullName}</p>
          <p className="text-muted-foreground text-xs">Giảng viên</p>
        </div>
      </div>
    </div>
  )
}

export default DashboardHeader
