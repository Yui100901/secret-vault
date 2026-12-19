# Secret Vault 整库快照 v1

[English](snapshots.en.md) · 简体中文 · [恢复步骤](user-guide.md#整库备份与恢复)

从 0.6.0 开始支持，扩展名为 `.svault`。此格式与数据库 schema 2、库头格式 1、KDF 配置 1 对应，独立于迁移格式 `.pvault`。旧版应用不支持整库快照。若需单独的文件密码、账号子集或合并，请使用加密迁移。

## 二进制布局

所有整数均为无符号大端。文件上限 64 MiB。加密数据沿用数据库中的原始密文。

| 顺序 | 数据 | 长度 |
| --- | --- | --- |
| 1 | ASCII `PVLTSNP1`，末字节表示版本 | 8 |
| 2 | vault_id、salt、daily_box、reveal_box | 16 + 16 + 168 + 72 |
| 3 | 账号布局行 | 变长 |
| 4 | 账号数 | 4 |
| 5 | 按原始 ID 严格递增的账号，每条含 ID 与记录行 | 16 + 行长度 |
| 6 | XChaCha20-Poly1305 随机 nonce 与认证标签 | 24 + 16 |

每行包含 8 字节修订号、4 字节密文长度和密文本身。修订号和长度遵循 SQLite 表约束。最后一段使用日常记录密钥，明文为空，附加认证数据为前面全部字节，包含用途、版本、库头、布局、数量、ID 和记录。行密文及敏感字段仍有各自的独立验证。语言偏好、后台保护设置、剪贴板、授权和未保存的内容不随库恢复。

## 恢复边界

生成时核对会话版本与磁盘状态，写入新文件并同步回读。已有库必须先验证当前主密码并完成可恢复备份。恢复先在内存校验来源口令、全文件认证、每个字段、第三方关联和两套排序。校验后仅暂存加密数据，确认令牌最多有效五分钟，取消或锁定会撤销。写入使用同一个 SQLite IMMEDIATE 事务，重新检查旧库，回读新库，提交前再检查锁定状态。中途失败会回滚。

恢复仍需使用生成快照时的主密码。修改主密码不会撤销旧快照。快照包含相同的加密密钥，发生泄露时请在服务端更换相关凭据。保存前请核对路径，保留一份在其他设备上验证过的备份。

## Compatibility

Secret Vault 0.6.0 supports version 1 whole-vault snapshots up to 64 MiB. Restore with the password in use when the file was created. A later password change does not invalidate an older file. Use encrypted transfer for selected accounts or a separate file password. On an existing installation, save the verified rollback snapshot separately before confirming replacement.

## 虚构样本与验证

运行 `cargo test --locked -p vault-core --test flows restore` 和 `cargo test --locked -p vault-core --test flows snapshot`。测试在临时目录生成空库、关联账号、保留旧口令的快照和损坏样本，检查取消、目标改变、中断回滚和隔离恢复。平台安装测试使用 `tests/fixtures/transfer/all.json` 中的虚构记录核对全部字段及布局。
