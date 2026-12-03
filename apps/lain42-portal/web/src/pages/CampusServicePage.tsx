import { ArrowUpRight, GraduationCap } from "lucide-react";
import { Card } from "../components/ui/primitives";

export function CampusServicePage() {
  return <div className="operations space-y-4">
    <h1 className="flex items-center gap-2"><GraduationCap aria-hidden="true" /> 校园服务</h1>
    <Card className="ops-card">
      <h2>校园跑 · 跑都不跑</h2>
      <p className="ops-muted">校园跑的正式订单和畅跑卡权益由 lain42.top 管理。使用主站账户查看已开通权益、购买或续费。</p>
      <div className="ops-toolbar">
        <a className="ops-button" href="https://lain42.top/shop">主站商城 <ArrowUpRight size={16} /></a>
        <a className="ops-button" href="https://lain42.top/account">主站我的账户 <ArrowUpRight size={16} /></a>
      </div>
    </Card>
    <Card className="ops-card">
      <h2>校园学术代理</h2>
      <p className="ops-muted">使用现有订阅时，继续从原购买站点取得订阅地址和续费记录。</p>
      <a className="ops-button" href="https://lain42.top/sub/">主站订阅中心 <ArrowUpRight size={16} /></a>
    </Card>
  </div>;
}
