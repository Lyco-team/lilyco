# Lilyco 账户池 / BYO 私有池服务

## 已实现

- 任意网站用户通过 portal token 进入自己的默认私有池。
- WorkBuddy / Qoder / Trae 凭证加密入库，列表和 API 不返回明文。
- 用户可添加、启停、删除账号，执行手动/API 签到，查看签到记录。
- Agent 通过 `X-Pool-API-Key` 使用私有池接口；创建时一次性返回明文 Key，服务端只存哈希和前缀。
- 服务端调度器只访问服务器侧 Buddy Switch，不在本机执行签到。

## Agent 接口

```text
GET  /api/v1/agent/accounts
POST /api/v1/agent/checkin
Header: X-Pool-API-Key: lpool_...
Body:   {"account_ids":[], "dry_run":false}
```

`account_ids` 为空时自动选择当前池全部 active 账号。

公网网关路径需另行发布；在未完成统一验证前，只通过服务器本机端口调试：

```bash
curl -sS http://127.0.0.1:8793/health
```

## 凭证 JSON

```json
{"kind":"cookie","cookie":"...","scope":"wb-cn","region":"cn"}
{"kind":"pat","pat":"...","scope":"qoder-cn"}
{"kind":"jwt","name":"...","jwt":"...","variant":"cn"}
```

## 部署

```bash
bash deploy/all-dev.sh
```

## 验证

```bash
# 服务器本机调试
curl -sS http://127.0.0.1:8793/health
```

