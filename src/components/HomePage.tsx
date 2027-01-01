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
import { useMemo, useState } from "react";
import {
  Badge,
  Button,
  Caption1,
  Card,
  Subtitle1,
  Subtitle2,
  makeStyles,
  mergeClasses,
  motionTokens,
  shorthands,
  tokens,
} from "@fluentui/react-components";
import {
  Apps24Regular,
  ArrowRight16Regular,
  Desktop24Regular,
  Globe24Regular,
  GridDots20Regular,
  ShieldCheckmark20Regular,
  Sparkle24Regular,
} from "@fluentui/react-icons";
import { APPS, MENU_CATEGORIES } from "../apps/catalog";
import type { AppId, MenuCategoryId, TopMenuId } from "../apps/types";
import AppIcon from "../apps/AppIcon";
import { isTauri } from "../lib/ipc";
import { PageEnter, StaggerItem } from "./Motion";

export interface HomePageProps {
  transferSummary: string | null;
  onSelectApp: (id: AppId) => void;
  onOpenMenu: (menu: TopMenuId) => void;
}

const useStyles = makeStyles({
  container: {
    width: "100%",
    maxWidth: "1120px",
    margin: "0 auto",
    padding: "clamp(12px, 2vw, 24px)",
    boxSizing: "border-box",
    display: "flex",
    flexDirection: "column",
    gap: tokens.spacingVerticalL,
  },
  toolbar: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    justifyContent: "space-between",
    gap: tokens.spacingHorizontalS,
    paddingBottom: tokens.spacingVerticalM,
    borderBottom: `1px solid ${tokens.colorNeutralStroke2}`,
  },
  actions: {
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalS,
  },
  statsGrid: {
    display: "grid",
    gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 202px), 1fr))",
    gap: tokens.spacingHorizontalM,
  },
  statCard: {
    padding: tokens.spacingHorizontalM,
    display: "flex",
    flexDirection: "row",
    alignItems: "center",
    gap: tokens.spacingHorizontalM,
    transitionProperty: "transform, box-shadow, border-color",
    transitionDuration: `${motionTokens.durationFast}ms`,
    transitionTimingFunction: motionTokens.curveDecelerateMax,
    ":hover": {
      transform: "translateY(-2px)",
      boxShadow: tokens.shadow8,
      ...shorthands.borderColor(tokens.colorBrandStroke2),
    },
  },
  statIcon: {
    width: "36px",
    height: "36px",
    borderRadius: tokens.borderRadiusMedium,
    backgroundColor: tokens.colorBrandBackground2,
    color: tokens.colorBrandForeground1,
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    flexShrink: 0,
  },
  statBody: {
    display: "flex",
    flexDirection: "column",
    gap: "2px",
    minWidth: 0,
  },
  sectionHeader: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    justifyContent: "space-between",
    gap: tokens.spacingHorizontalM,
  },
  filterBar: {
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalXS,
    flexWrap: "wrap",
  },
  filterPill: {
    padding: `6px ${tokens.spacingHorizontalM}`,
    borderRadius: tokens.borderRadiusMedium,
    ...shorthands.border("1px", "solid", tokens.colorNeutralStroke2),
    backgroundColor: tokens.colorNeutralBackground1,
    color: tokens.colorNeutralForeground2,
    fontSize: tokens.fontSizeBase200,
    fontWeight: tokens.fontWeightMedium,
    cursor: "pointer",
    transitionProperty: "background-color, border-color, color, transform",
    transitionDuration: `${motionTokens.durationFast}ms`,
    transitionTimingFunction: motionTokens.curveDecelerateMid,
    ":hover": {
      ...shorthands.borderColor(tokens.colorBrandStroke1),
      color: tokens.colorBrandForeground1,
    },
  },
  filterPillActive: {
    backgroundColor: tokens.colorBrandBackground,
    ...shorthands.borderColor(tokens.colorBrandBackground),
    color: tokens.colorNeutralForegroundOnBrand,
    ":hover": {
      backgroundColor: tokens.colorBrandBackgroundHover,
      color: tokens.colorNeutralForegroundOnBrand,
    },
  },
  appGrid: {
    display: "grid",
    gridTemplateColumns: "repeat(auto-fill, minmax(min(100%, 270px), 1fr))",
    gap: tokens.spacingHorizontalM,
  },
  appCard: {
    width: "100%",
    display: "flex",
    alignItems: "center",
    minHeight: "84px",
    gap: tokens.spacingVerticalM,
    padding: tokens.spacingHorizontalM,
    borderRadius: tokens.borderRadiusLarge,
    ...shorthands.border("1px", "solid", tokens.colorNeutralStroke2),
    backgroundColor: tokens.colorNeutralBackground1,
    textAlign: "left",
    cursor: "pointer",
    transitionProperty: "border-color, box-shadow, transform, background-color",
    transitionDuration: `${motionTokens.durationFast}ms`,
    transitionTimingFunction: motionTokens.curveDecelerateMax,
    ":hover": {
      ...shorthands.borderColor(tokens.colorBrandStroke1),
      boxShadow: tokens.shadow4,
      transform: "translateY(-3px)",
    },
    ":active": {
      transform: "translateY(-1px) scale(0.99)",
    },
  },
  appIconBox: {
    width: "36px",
    height: "36px",
    borderRadius: tokens.borderRadiusMedium,
    backgroundColor: tokens.colorBrandBackground2,
    color: tokens.colorBrandForeground1,
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    flexShrink: 0,
  },
  emptyBox: {
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalM,
    padding: tokens.spacingHorizontalXL,
    borderRadius: tokens.borderRadiusLarge,
    ...shorthands.border("1px", "dashed", tokens.colorBrandStroke2),
    backgroundColor: tokens.colorNeutralBackground1,
  },
});

function getFormattedDate(): string {
  return new Intl.DateTimeFormat("zh-CN", {
    weekday: "long",
    year: "numeric",
    month: "long",
    day: "numeric",
  }).format(new Date());
}

export default function HomePage({
  transferSummary,
  onSelectApp,
  onOpenMenu,
}: HomePageProps) {
  const styles = useStyles();
  const [filter, setFilter] = useState<"all" | MenuCategoryId>("all");

  const dateText = useMemo(() => getFormattedDate(), []);
  const desktopMode = isTauri();

  const visibleApps =
    filter === "all" ? APPS : APPS.filter((app) => app.category === filter);

  return (
    <PageEnter>
      <main className={styles.container}>
        <section className={styles.toolbar} aria-label="工作台">
          <div className={styles.actions}>
            <Subtitle1>工作台</Subtitle1>
            <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>{dateText}</Caption1>
          </div>
          <div className={styles.actions}>
            <Button
              appearance="primary"
              size="small"
              icon={<GridDots20Regular />}
              onClick={() => onOpenMenu("omini")}
            >
              全部服务
            </Button>
            <Button
              appearance="secondary"
              size="small"
              icon={<ShieldCheckmark20Regular />}
              onClick={() => onSelectApp("file-checksum")}
            >
              文件校验
            </Button>
          </div>
        </section>

        {/* Workspace Status Strip */}
        <section className={styles.statsGrid} aria-label="工作台概览">
          <StaggerItem delay={40}>
            <Card appearance="outline" className={styles.statCard}>
              <div className={styles.statIcon}>
                <Apps24Regular />
              </div>
              <div className={styles.statBody}>
                <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                  可用工具
                </Caption1>
                <Subtitle1 style={{ fontVariantNumeric: "tabular-nums" }}>
                  {APPS.length} 个工具
                </Subtitle1>
                <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                  共 {MENU_CATEGORIES.length} 个分类
                </Caption1>
              </div>
            </Card>
          </StaggerItem>

          {desktopMode && <StaggerItem delay={90}>
            <Card
              appearance="outline"
              className={styles.statCard}
              onClick={() => onSelectApp("file-transfer")}
              style={{ cursor: "pointer" }}
            >
              <div className={styles.statIcon}>
                <Globe24Regular />
              </div>
              <div className={styles.statBody}>
                <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                  局域网传输
                </Caption1>
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <Subtitle1>{transferSummary ? "运行中" : "未启动"}</Subtitle1>
                  <Badge
                    appearance="tint"
                    color={transferSummary ? "success" : "informative"}
                    size="small"
                  >
                    {transferSummary ? "在线" : "空闲"}
                  </Badge>
                </div>
                <Caption1
                  style={{
                    color: tokens.colorNeutralForeground3,
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                  }}
                >
                  {transferSummary ?? "点击互传文件或开启网页共享"}
                </Caption1>
              </div>
            </Card>
          </StaggerItem>}

          <StaggerItem delay={140}>
            <Card appearance="outline" className={styles.statCard}>
              <div className={styles.statIcon}>
                <Desktop24Regular />
              </div>
              <div className={styles.statBody}>
                <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                  运行环境
                </Caption1>
                <Subtitle1>{desktopMode ? "桌面版" : "浏览器预览"}</Subtitle1>
                <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                  {desktopMode ? "本地运行" : "部分功能需使用桌面版"}
                </Caption1>
              </div>
            </Card>
          </StaggerItem>
        </section>

        {/* Feature Matrix with Category Filters */}
        <section style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <div className={styles.sectionHeader}>
            <Subtitle1>快速启动</Subtitle1>
            <div className={styles.filterBar} role="tablist" aria-label="按分类筛选">
              <button
                type="button"
                role="tab"
                aria-selected={filter === "all"}
                className={mergeClasses(
                  styles.filterPill,
                  filter === "all" && styles.filterPillActive,
                )}
                onClick={() => setFilter("all")}
              >
                全部 ({APPS.length})
              </button>
              {MENU_CATEGORIES.map((cat) => {
                const count = APPS.filter((a) => a.category === cat.id).length;
                return (
                  <button
                    key={cat.id}
                    type="button"
                    role="tab"
                    aria-selected={filter === cat.id}
                    className={mergeClasses(
                      styles.filterPill,
                      filter === cat.id && styles.filterPillActive,
                    )}
                    onClick={() => setFilter(cat.id)}
                  >
                    {cat.label} ({count})
                  </button>
                );
              })}
            </div>
          </div>

          {visibleApps.length > 0 ? (
            <div className={styles.appGrid}>
              {visibleApps.map((app, idx) => (
                <StaggerItem key={`${filter}-${app.id}`} delay={idx * 40}>
                  <button
                    type="button"
                    className={styles.appCard}
                    onClick={() => onSelectApp(app.id)}
                  >
                    <div className={styles.appIconBox}>
                      <AppIcon name={app.icon} size={22} />
                    </div>
                    <div className={styles.statBody} style={{ flex: 1 }}>
                      <Subtitle2>{app.name}</Subtitle2>
                      <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                        {app.description}
                      </Caption1>
                    </div>
                    <ArrowRight16Regular style={{ color: tokens.colorBrandForeground1 }} />
                  </button>
                </StaggerItem>
              ))}
            </div>
          ) : (
            <StaggerItem delay={30}>
              <div className={styles.emptyBox}>
                <div className={styles.statIcon}>
                  <Sparkle24Regular />
                </div>
                <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                  <Subtitle2>智能工具尚未上线</Subtitle2>
                  <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                    后续将支持管理 MCP 服务、查看 AI 工具和编排工作流。
                  </Caption1>
                </div>
              </div>
            </StaggerItem>
          )}
        </section>
      </main>
    </PageEnter>
  );
}
