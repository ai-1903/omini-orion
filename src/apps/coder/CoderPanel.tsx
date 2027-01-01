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
  Switch,
  Tab,
  TabList,
  Text,
  Textarea,
  tokens,
} from "@fluentui/react-components";
import { ArrowSwap20Regular, Copy20Regular, Checkmark20Regular } from "@fluentui/react-icons";
import DeleteButton from "../../components/DeleteButton";
import { Choice, Problem, useToolStyles } from "../../components/ToolControls";
import { convert, formats, parseJwt, uuid } from "./codec";
import { instant, offset, wall, zones } from "./time";

function Copy({ value, label }: { value: string; label?: string }) {
  const [status, set] = useState("");
  useEffect(() => {
    if (status) {
      const id = setTimeout(() => set(""), 1600);
      return () => clearTimeout(id);
    }
  }, [status]);
  return (
    <Button
      appearance={label ? "secondary" : "subtle"}
      aria-label={status || label || "复制 " + value}
      title={status || label || "复制"}
      disabled={!value}
      icon={status === "已复制" ? <Checkmark20Regular /> : <Copy20Regular />}
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(value);
          set("已复制");
        } catch {
          set("复制失败");
        }
      }}
    >
      {label ? status || label : status === "复制失败" ? status : null}
    </Button>
  );
}

function Encoding() {
  const s = useToolStyles();
  const [from, setFrom] = useState(formats[0]),
    [to, setTo] = useState(formats[1]),
    [input, setInput] = useState("");
  const result = useMemo(() => {
    try {
      return convert(input, from, to);
    } catch {
      return null;
    }
  }, [input, from, to]);
  return (
    <>
      <div className={s.row}>
        <Button
          appearance="primary"
          icon={<ArrowSwap20Regular />}
          disabled={result === null}
          onClick={() => {
            setFrom(to);
            setTo(from);
            setInput(result ?? "");
          }}
        >
          互换方向
        </Button>
        <Copy label="复制结果" value={result ?? ""} />
        <DeleteButton
          disabled={!input}
          message="确定清空源文本和转换结果吗？"
          onConfirm={() => setInput("")}
        >
          清空
        </DeleteButton>
      </div>
      <div className={s.grid}>
        {["源格式", "目标格式"].map((label, i) => (
          <div key={label} className={s.stack}>
            <Field label={label}>
              <Choice
                label={label}
                options={formats}
                value={i ? to : from}
                onChange={i ? setTo : setFrom}
              />
            </Field>
            <Textarea
              aria-label={i ? "转换结果" : "源文本"}
              textarea={{ className: s.mono, spellCheck: false }}
              resize="none"
              rows={13}
              readOnly={!!i}
              placeholder={i ? "转换结果" : "请输入要转换的内容"}
              value={i ? (result ?? "") : input}
              onChange={(_, d) => {
                if (!i) setInput(d.value);
              }}
            />
          </div>
        ))}
      </div>
      <Problem
        message={result === null ? "无法按 " + from + " 解码，请检查输入格式及 UTF-8 字节序列。" : ""}
      />
    </>
  );
}

function useClock() {
  const [now, set] = useState(Date.now);
  useEffect(() => {
    const id = setInterval(() => set(Date.now()), 1000);
    return () => clearInterval(id);
  }, []);
  return now;
}
function Jwt() {
  const s = useToolStyles(),
    now = useClock();
  const [input, set] = useState("");
  const data = useMemo(() => {
    try {
      return parseJwt(input);
    } catch {
      return null;
    }
  }, [input]);
  const [, exp, nbf] = data?.claims ?? [];
  const expired = exp !== undefined && exp <= now,
    early = nbf !== undefined && nbf > now;
  return (
    <>
      <Field label="JWT 字符串" hint="仅在本地解析，时间状态仅依据 exp 和 nbf，未验证签名。">
        <Textarea
          rows={4}
          textarea={{ spellCheck: false, className: s.mono }}
          value={input}
          onChange={(_, d) => set(d.value)}
          placeholder="Header.Payload.Signature"
        />
      </Field>
      <Problem
        message={input.trim() && !data ? "无法解析 JWT，请检查三段 Base64URL、JSON 和时间声明。" : ""}
      />
      {data && (
        <>
          <Card appearance="outline">
            <div className={s.row}>
              {["iat 签发时间", "exp 过期时间", "nbf 生效时间"].map((label, i) => {
                const ms = data.claims[i];
                return (
                  <div key={label} style={{ flex: "1 1 200px" }}>
                    <Text block weight="semibold">
                      {label}
                    </Text>
                    <Text className={s.mono}>
                      {ms === undefined
                        ? "未提供"
                        : new Date(ms).toISOString().replace("T", " ").replace(".000Z", " UTC")}
                    </Text>
                  </div>
                );
              })}
              <Badge
                appearance="tint"
                color={
                  expired ? "danger" : early ? "warning" : exp === undefined ? "informative" : "success"
                }
              >
                {expired ? "已过期" : early ? "未生效" : exp === undefined ? "无过期时间" : "有效"}
              </Badge>
            </div>
          </Card>
          <div className={s.grid}>
            {["Header (JSON)", "Payload (JSON)"].map((label, i) => (
              <Field key={label} label={label}>
                <Textarea
                  readOnly
                  rows={10}
                  textarea={{ className: s.mono }}
                  value={JSON.stringify(i ? data.payload : data.header, null, 2)}
                />
              </Field>
            ))}
          </div>
          <Field label="Signature">
            <Textarea readOnly value={data.signature || "无签名"} />
          </Field>
        </>
      )}
    </>
  );
}

function Clock() {
  const now = useClock(),
    s = useToolStyles();
  return (
    <Card appearance="filled-alternative" style={{ background: tokens.colorBrandBackground2 }}>
      <div className={s.row}>
        {[
          new Date(now).toISOString().replace("T", " ").slice(0, -1),
          String(Math.floor(now / 1000)),
          String(now),
        ].map((v, i) => (
          <div key={i} style={{ flex: "1 1 240px" }}>
            <Text weight="semibold">{["当前 UTC 时间", "秒级时间戳", "毫秒级时间戳"][i]}</Text>
            <div className={s.row}>
              <Text className={s.mono}>{v}</Text>
              <Copy value={v} />
            </div>
          </div>
        ))}
      </div>
    </Card>
  );
}
function Zone({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
}) {
  return (
    <Field label={label}>
      <Choice label={label} options={zones} value={value} onChange={onChange} />
    </Field>
  );
}
function DateField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange?: (v: string) => void;
}) {
  return (
    <Field label={label}>
      <Input
        type="datetime-local"
        step="0.001"
        readOnly={!onChange}
        value={value}
        onChange={(_, d) => onChange?.(d.value)}
      />
    </Field>
  );
}
function Time() {
  const s = useToolStyles();
  const [zone, setZone] = useState("UTC"),
    [unit, setUnit] = useState("毫秒"),
    [stamp, setStamp] = useState(() => String(Date.now()));
  const [draft, setDraft] = useState<string | null>(null);
  const [source, setSource] = useState(zones[1]),
    [target, setTarget] = useState(zones[4]),
    [date, setDate] = useState(() => wall(Date.now(), zones[1]));
  const scale = unit === "秒" ? 1000 : 1;
  const ms = Math.round(Number(stamp) * scale);
  const valid =
    /^-?\d+(\.\d{1,3})?$/.test(stamp) &&
    (scale === 1000 || !stamp.includes(".")) &&
    ms >= -62135596800000 &&
    ms < 253402300800000;
  const matches = instant(date, source),
    utc = matches[0];
  const diff = utc === undefined ? 0 : (offset(utc, target) - offset(utc, source)) / 3600000;
  const warning = "该时间不存在或对应两个时刻，请检查夏令时切换或改用 UTC。";
  return (
    <>
      <Clock />
      <Card appearance="outline">
        <Text weight="semibold">时间戳与日期时间互转</Text>
        <div className={s.grid}>
          <Field label="时间戳单位">
            <Choice
              label="时间戳单位"
              options={["秒", "毫秒"]}
              value={unit}
              onChange={(v) => {
                setUnit(v);
                if (valid) setStamp(String(ms / (v === "秒" ? 1000 : 1)));
              }}
            />
          </Field>
          <Zone
            label="日期时区"
            value={zone}
            onChange={(v) => {
              setZone(v);
              setDraft(null);
            }}
          />
          <Field label="时间戳">
            <Input
              value={stamp}
              onChange={(_, d) => {
                setDraft(null);
                setStamp(d.value);
              }}
            />
          </Field>
          <DateField
            label="日期时间"
            value={draft ?? (valid ? wall(ms, zone) : "")}
            onChange={(v) => {
              const times = instant(v, zone);
              setDraft(times.length === 1 ? null : v);
              setStamp(times.length === 1 ? String(times[0] / scale) : "");
            }}
          />
        </div>
        <Problem message={draft ? warning : stamp && !valid ? "请输入有效的时间戳。" : ""} />
      </Card>
      <Card appearance="outline">
        <div className={s.row}>
          <Text weight="semibold">跨时区时差转换</Text>
          {utc !== undefined && matches.length === 1 && (
            <Badge appearance="tint" color="brand">
              {diff > 0 ? "+" : ""}
              {diff} 小时
            </Badge>
          )}
        </div>
        <div className={s.grid}>
          <Zone label="源时区" value={source} onChange={setSource} />
          <Zone label="目标时区" value={target} onChange={setTarget} />
          <DateField label="源日期时间" value={date} onChange={setDate} />
          <DateField label="目标日期时间" value={matches.length === 1 ? wall(utc, target) : ""} />
        </div>
        <Problem message={date && matches.length !== 1 ? warning : ""} />
      </Card>
    </>
  );
}
const versions = ["UUID v4 (随机)", "UUID v7 (时间有序)"];
function Uuids() {
  const s = useToolStyles();
  const [count, setCount] = useState("5"),
    [version, setVersion] = useState(versions[0]),
    [upper, setUpper] = useState(false),
    [compact, setCompact] = useState(false),
    [ids, setIds] = useState<string[]>([]);
  const valid = Number.isInteger(+count) && +count >= 1 && +count <= 50;
  const values = ids
    .map((id) => (upper ? id.toUpperCase() : id))
    .map((id) => (compact ? id.replaceAll("-", "") : id));
  return (
    <>
      <div className={s.grid}>
        <Field label="生成数量（1–50）" validationMessage={valid ? undefined : "请输入 1 至 50 的整数"}>
          <Input type="number" min={1} max={50} value={count} onChange={(_, d) => setCount(d.value)} />
        </Field>
        <Field label="版本">
          <Choice label="版本" options={versions} value={version} onChange={setVersion} />
        </Field>
        <Switch label="大写字母" checked={upper} onChange={(_, d) => setUpper(d.checked)} />
        <Switch label="移除连字符 (-)" checked={compact} onChange={(_, d) => setCompact(d.checked)} />
      </div>
      <div className={s.row}>
        <Button
          appearance="primary"
          disabled={!valid}
          onClick={() => setIds(Array.from({ length: +count }, () => uuid(version === versions[1])))}
        >
          生成
        </Button>
        <Copy label="全部复制" value={values.join("\n")} />
      </div>
      {values.length > 0 && (
        <Card appearance="outline">
          {values.map((v) => (
            <div className={s.row} key={v}>
              <Text className={s.mono} style={{ flex: 1 }}>
                {v}
              </Text>
              <Copy value={v} />
            </div>
          ))}
        </Card>
      )}
    </>
  );
}
const tabs = ["编码互转", "JWT 解析", "时间戳与时差（UTC 基准）", "UUID 生成"];
export default function CoderPanel() {
  const s = useToolStyles(),
    [tab, set] = useState(0);
  const Panel = [Encoding, Jwt, Time, Uuids][tab];
  return (
    <div className={s.stack}>
      <TabList
        style={{ overflowX: "auto", whiteSpace: "nowrap" }}
        selectedValue={tab}
        onTabSelect={(_, d) => set(Number(d.value))}
      >
        {tabs.map((label, i) => (
          <Tab key={label} value={i}>
            {label}
          </Tab>
        ))}
      </TabList>
      <Panel />
    </div>
  );
}
