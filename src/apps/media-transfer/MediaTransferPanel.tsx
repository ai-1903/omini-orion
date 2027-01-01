/*
 * Copyright (c) 2026-2027 iCerya
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
import { useEffect, useMemo, useState } from "react";
import {
  Badge,
  Button,
  Card,
  Field,
  Input,
  Slider,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableHeader,
  TableHeaderCell,
  TableRow,
  Text,
} from "@fluentui/react-components";
import { ArrowSync20Regular } from "@fluentui/react-icons";
import DropZone from "../../components/DropZone";
import PathPickerField from "../../components/PathPickerField";
import { Choice, Problem, useToolStyles } from "../../components/ToolControls";
import { call, errorText } from "../../lib/ipc";

type Result = {
  sourcePath: string;
  outputPath: string;
  sourceBytes: number;
  outputBytes: number;
  width: number;
  height: number;
  savedPercent: number;
};
const name = (path: string) => path.split(/[\\/]/).pop();
function size(bytes: number) {
  const unit = bytes < 1024 ? 0 : bytes < 1048576 ? 1 : bytes < 1073741824 ? 2 : 3;
  return (bytes / 1024 ** unit).toFixed(unit ? 1 : 0) + " " + ["B", "KB", "MB", "GB"][unit];
}
const valid = (n: string) => !n || (/^\d+$/.test(n) && +n > 0 && +n <= 4294967295);

export default function MediaTransferPanel() {
  const s = useToolStyles();
  const [inputs, setInputs] = useState<string[]>([]);
  const [targetFormat, setFormat] = useState("WebP"),
    [quality, setQuality] = useState(85);
  const [width, setWidth] = useState(""),
    [height, setHeight] = useState("");
  const [stripMetadata, setStrip] = useState(true),
    [outputDir, setDir] = useState("");
  const [results, setResults] = useState<Result[]>([]),
    [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  const [estimate, setEstimate] = useState("");
  const request = useMemo(() => ({
    inputs,
    targetFormat: targetFormat.toLowerCase(),
    quality,
    maxWidth: width ? +width : null,
    maxHeight: height ? +height : null,
    stripMetadata,
  }), [inputs, targetFormat, quality, width, height, stripMetadata]);
  useEffect(() => {
    if (!inputs.length || !valid(width) || !valid(height)) {
      setEstimate("");
      return;
    }
    let active = true;
    setEstimate("估算中…");
    const timer = window.setTimeout(() => {
      call<number>("media_estimate_size", { req: request }).then(
        bytes => { if (active) setEstimate("预计约 " + size(bytes)); },
        () => { if (active) setEstimate("无法估算"); },
      );
    }, 300);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [request, inputs, width, height]);

  async function start() {
    setBusy(true);
    setError("");
    setResults([]);
    try {
      setResults(
        await call<Result[]>("media_convert_images", {
          req: {
            ...request,
            outputDir: outputDir.trim() || null,
          },
        }),
      );
    } catch (e) {
      setError("转换失败，部分文件可能已输出。" + errorText(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className={s.stack}>
      <div inert={busy} className={s.stack}>
        <DropZone
          label="源图片"
          multiple
          accept=".jpg,.jpeg,.webp,.png,.bmp,.ico"
          paths={inputs}
          onChange={setInputs}
          hint="可一次选择多张图片"
        />
        <Card appearance="outline">
          <div className={s.grid}>
            <Field label="目标格式">
              <Choice
                label="目标格式"
                value={targetFormat}
                options={["WebP", "PNG", "JPEG", "BMP", "ICO"]}
                onChange={setFormat}
              />
            </Field>
            {["JPEG", "WebP"].includes(targetFormat) ? (
              <Field label={"压缩质量 · " + quality}>
                <Slider
                  style={{ height: 32 }}
                  min={10}
                  max={100}
                  value={quality}
                  onChange={(_, d) => setQuality(d.value)}
                />
              </Field>
            ) : (
              <Field label="尺寸说明">
                <Text style={{ lineHeight: "32px" }}>
                  {targetFormat === "ICO" ? "图标最大为 256 × 256 像素" : "保持原始宽高比，仅缩小图片"}
                </Text>
              </Field>
            )}
            {["最大宽度", "最大高度"].map((label, i) => (
              <Field
                key={label}
                label={label + "（像素）"}
                validationMessage={valid(i ? height : width) ? undefined : "请输入有效的正整数"}
              >
                <Input
                  type="number"
                  min={1}
                  placeholder="不限"
                  value={i ? height : width}
                  onChange={(_, d) => (i ? setHeight : setWidth)(d.value)}
                />
              </Field>
            ))}
          </div>
          <PathPickerField
            label="输出目录"
            mode="folder"
            value={outputDir}
            onChange={setDir}
            placeholder="留空则保存到各源文件所在目录"
          />
          <Switch
            label="清除 EXIF 隐私元数据"
            checked={stripMetadata}
            onChange={(_, d) => setStrip(d.checked)}
          />
        </Card>
      </div>
      <div className={s.row}>
        <Button
          appearance="primary"
          icon={<ArrowSync20Regular />}
          disabled={busy || !inputs.length || !valid(width) || !valid(height)}
          onClick={start}
        >
          {busy ? "正在转换" : "开始转换"}
        </Button>
        {estimate && <Badge aria-live="polite" appearance="tint" color="informative">{estimate}</Badge>}
        {!!results.length && <Text>上次转换完成，共 {results.length} 张</Text>}
      </div>
      <Problem message={error} />
      {!!results.length && (
        <div style={{ overflowX: "auto" }}>
          <Table className={s.table} aria-label="转换结果">
            <TableHeader>
              <TableRow>
                {["源文件", "输出文件", "输出尺寸", "原大小 → 新大小", "节省空间"].map((h, i) => (
                  <TableHeaderCell key={h} style={{ width: ["22%", "22%", "17%", "25%", "14%"][i] }}>
                    {h}
                  </TableHeaderCell>
                ))}
              </TableRow>
            </TableHeader>
            <TableBody>
              {results.map((r) => (
                <TableRow key={r.outputPath}>
                  <TableCell title={r.sourcePath}>{name(r.sourcePath)}</TableCell>
                  <TableCell title={r.outputPath}>{name(r.outputPath)}</TableCell>
                  <TableCell>
                    {r.width} × {r.height}
                  </TableCell>
                  <TableCell>
                    {size(r.sourceBytes)} → {size(r.outputBytes)}
                  </TableCell>
                  <TableCell>
                    <Badge appearance="tint" color={r.savedPercent > 0 ? "success" : "informative"}>
                      {r.savedPercent.toFixed(1)}%
                    </Badge>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      )}
    </div>
  );
}
