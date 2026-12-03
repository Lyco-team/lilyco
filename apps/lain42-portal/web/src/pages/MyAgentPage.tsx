import { Bot } from "lucide-react";
import { getPoolApiBase, type MeResponse } from "../lib/api";
import { Button, Card } from "../components/ui/primitives";

export function MyAgentPage({
  me,
  onNeedAuth,
  onOpenApiKeys,
}: {
  me: MeResponse | null;
  onNeedAuth: () => void;
  onOpenApiKeys: () => void;
}) {
  if (!me) {
    return (
      <Card className="p-6">
        <h1 className="text-xl font-semibold">我的 Agent</h1>
        <p className="mt-2 text-sm text-muted-foreground">登录后生成私有池 API Key，任意 Agent 即可用你的 Key 接入。</p>
        <Button className="mt-4" variant="emerald" onClick={onNeedAuth}>去登录</Button>
      </Card>
    );
  }

  return (
    <div className="space-y-5">
      <div>
        <h1 className="flex items-center gap-2 text-2xl font-semibold"><Bot className="h-5 w-5" />我的 Agent</h1>
        <p className="mt-1 text-sm text-muted-foreground">Agent 通过你的 API Key 只访问你自己的私有池账号。</p>
      </div>
      <Card className="p-5">
        <h2 className="font-semibold">接入方式</h2>
        <ol className="mt-3 list-decimal space-y-2 pl-5 text-sm text-muted-foreground">
          <li>在“我的账号池”接入自己的 WorkBuddy / Qoder / Trae 账号。</li>
          <li>在“API Key”页面创建一把私有池 Key。</li>
          <li>Agent 请求时带 <code className="break-all rounded bg-muted px-1 py-0.5">X-Pool-API-Key: lpool_...</code>。</li>
        </ol>
        <div className="mt-4 rounded-lg border bg-muted/30 p-3 text-xs">
          <div className="font-medium">可用接口</div>
          <div className="mt-1 break-all font-mono">GET {getPoolApiBase()}/agent/accounts</div>
          <div className="break-all font-mono">POST {getPoolApiBase()}/agent/checkin</div>
        </div>
        <Button className="mt-4" variant="emerald" onClick={onOpenApiKeys}>去创建 API Key</Button>
      </Card>
    </div>
  );
}
