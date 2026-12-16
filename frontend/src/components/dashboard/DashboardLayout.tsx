import DashboardHeader from './DashboardHeader'
import StatsCards from './StatsCards'

export default function DashboardLayout() {
  return (
    <div className="min-h-screen bg-slate-50/80">
      <DashboardHeader />
      <section className="mx-auto max-w-7xl p-4 sm:p-6 xl:p-8">
        <StatsCards />
      </section>
    </div>
  )
}
