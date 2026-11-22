#!/usr/bin/env python3
"""PVStudio 示例子进程插件：读取 stdin 传入的 PvDocument JSON，导出构件汇总 CSV。"""

import csv
import json
import os
import sys


def main() -> None:
    payload = json.load(sys.stdin)
    doc = payload.get("doc", {})
    output_dir = payload.get("output_dir", "output")
    meta = doc.get("meta", {})
    tag = (meta.get("equipment_tag") or "vessel").strip().replace("/", "_")
    name = meta.get("equipment_name") or "未命名设备"

    os.makedirs(output_dir, exist_ok=True)
    csv_path = os.path.join(output_dir, f"{tag}_插件构件汇总.csv")

    rows = []
    main_count = 0
    att_count = 0
    for ap in doc.get("assemblies", []):
        ap_name = ap.get("name", "装配点")
        for mc in ap.get("main_chain", []):
            main_count += 1
            rows.append([ap_name, "主构件", mc.get("name", ""), mc.get("material", ""), len(mc.get("attachments", []))])
            for att in mc.get("attachments", []):
                att_count += 1
                rows.append([ap_name, "附属件", att.get("name", ""), att.get("material", ""), 0])

    with open(csv_path, "w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["所属装配点", "分类", "构件名称", "材料牌号", "挂载附属件数"])
        writer.writerows(rows)

    result = {
        "status_message": f"插件导出完成：{tag} ({name}) 共 {main_count} 件主构件、{att_count} 件附属件 → {csv_path}",
        "commands": [],
        "exported_files": [csv_path],
    }
    json.dump(result, sys.stdout, ensure_ascii=False)


if __name__ == "__main__":
    main()
