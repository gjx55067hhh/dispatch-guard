# 任务书：解析器修复

## 过门记录
已读 worker-dispatch §三 CORE 全文；已运行 preflight，输出摘要：
OK: 任务书过门记录/四要素/汇报纪律（含水位）/附件/通道纪律齐全

## 目标
修复 ~/work/parser/parse.py 的「空行解析」bug，并补回归测试

## 结束
回归测试通过、红例被抓，报告落盘 ~/work/parser/report.md 并回报

## 产出
脚本 ~/work/parser/parse.py 与报告 ~/work/parser/report.md

## 边界
只改 parse.py 与其测试，不动其他模块

## 汇报纪律
阶段文件 ~/work/parser/stage.md，每10分钟写入水位；交接只交终局：结论/证据指针/缺口；工具大输出落文件留指针，回报只留摘要行

## 附件
- ~/work/parser/input.csv

## 推演单
- 必错排查：空行与注释行混淆、编码异常、未备份直接改文件，逐项红例验证
