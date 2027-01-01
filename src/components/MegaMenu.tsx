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
import { useEffect, useState } from "react";
import {
  Badge,
  Button,
  Caption1,
  Subtitle1,
  Subtitle2,
  Text,
  makeStyles,
  mergeClasses,
  motionTokens,
  shorthands,
  tokens,
} from "@fluentui/react-components";
import {
  ArrowRight16Regular,
  Dismiss20Regular,
  Settings20Regular,
  Home20Regular,
  Sparkle24Regular,
} from "@fluentui/react-icons";
import { APPS, MENU_CATEGORIES } from "../apps/catalog";
import type { AppDef, AppId, TopMenuId } from "../apps/types";
import AppIcon from "../apps/AppIcon";
import { BackdropPresence, MegaMenuPresence, StaggerItem } from "./Motion";
import { headerHeight } from "./TopNavBar";

export interface MegaMenuProps {
  openMenu: TopMenuId | null;
  activeApp: AppId | null;
  onSelectApp: (id: AppId) => void;
  onSettings: () => void;
  onGoHome: () => void;
  onClose: () => void;
}

const useStyles = makeStyles({
  backdrop: {
    position: "fixed",
    top: `${headerHeight}px`,
    left: 0,
    right: 0,
    bottom: 0,
    zIndex: 900,
    backgroundColor: "rgba(15, 23, 42, 0.28)",
    backdropFilter: "blur(3px)",
  },
  panelWrap: {
    position: "fixed",
    top: `${headerHeight}px`,
    left: 0,
    right: 0,
    zIndex: 950,
    transformOrigin: "top center",
    backgroundColor: tokens.colorNeutralBackground1,
    borderBottom: `1px solid ${tokens.colorNeutralStroke2}`,
    boxShadow: tokens.shadow28,
    maxHeight: `calc(100vh - ${headerHeight + 16}px)`,
    overflowY: "auto",
  },
  inner: {
    maxWidth: "1120px",
    margin: "0 auto",
    padding: "clamp(12px, 2vw, 24px)",
    display: "flex",
    flexDirection: "column",
    gap: tokens.spacingVerticalL,
  },
  header: {
    flexWrap: "wrap",
    display: "flex",
    alignItems: "flex-start",
    justifyContent: "space-between",
    gap: tokens.spacingHorizontalM,
    paddingBottom: tokens.spacingVerticalM,
    borderBottom: `1px solid ${tokens.colorNeutralStroke2}`,
  },
  headerLeft: {
    display: "flex",
    flexDirection: "column",
    gap: "2px",
  },
  headerActions: {
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalS,
  },
  grid: {
    display: "grid",
    gridTemplateColumns: "repeat(auto-fill, minmax(min(100%, 260px), 1fr))",
    gap: tokens.spacingHorizontalM,
  },
  tile: {
    width: "100%",
    display: "flex",
    alignItems: "flex-start",
    gap: tokens.spacingHorizontalM,
    padding: tokens.spacingHorizontalL,
    borderRadius: tokens.borderRadiusLarge,
    ...shorthands.border("1px", "solid", tokens.colorNeutralStroke2),
    backgroundColor: tokens.colorNeutralBackground1,
    textAlign: "left",
    cursor: "pointer",
    transitionProperty: "border-color, background-color, transform, box-shadow",
    transitionDuration: `${motionTokens.durationFast}ms`,
    transitionTimingFunction: motionTokens.curveDecelerateMax,
    ":hover": {
      ...shorthands.borderColor(tokens.colorBrandStroke1),
      backgroundColor: tokens.colorBrandBackground2,
      boxShadow: tokens.shadow8,
      transform: "translateY(-2px)",
    },
    ":active": {
      transform: "translateY(0) scale(0.99)",
    },
  },
  tileActive: {
    ...shorthands.borderColor(tokens.colorBrandStroke1),
    backgroundColor: tokens.colorBrandBackground2,
  },
  tileIconBox: {
    width: "40px",
    height: "40px",
    borderRadius: tokens.borderRadiusMedium,
    backgroundColor: tokens.colorBrandBackground2,
    color: tokens.colorBrandForeground1,
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    flexShrink: 0,
  },
  tileIconBoxActive: {
    backgroundColor: tokens.colorBrandBackground,
    color: tokens.colorNeutralForegroundOnBrand,
  },
  tileBody: {
    display: "flex",
    flexDirection: "column",
    gap: "4px",
    minWidth: 0,
    flex: 1,
  },
  tileTitleRow: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: tokens.spacingHorizontalS,
  },
  tileTitle: {
    fontWeight: tokens.fontWeightSemibold,
    color: tokens.colorNeutralForeground1,
  },
  tileDesc: {
    color: tokens.colorNeutralForeground3,
    lineHeight: "1.4",
  },
  ominiColumns: {
    display: "grid",
    gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 200px), 1fr))",
    gap: tokens.spacingHorizontalXL,
  },
  ominiColumn: {
    display: "flex",
    flexDirection: "column",
    gap: tokens.spacingVerticalS,
  },
  ominiCategoryHeader: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    paddingBottom: tokens.spacingVerticalXS,
    borderBottom: `1px solid ${tokens.colorNeutralStroke2}`,
    color: tokens.colorBrandForeground1,
    fontWeight: tokens.fontWeightSemibold,
    fontSize: tokens.fontSizeBase200,
    textTransform: "uppercase",
    letterSpacing: "0.04em",
  },
  ominiRowBtn: {
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalS,
    padding: `${tokens.spacingVerticalS} ${tokens.spacingHorizontalS}`,
    borderRadius: tokens.borderRadiusMedium,
    ...shorthands.border("1px", "solid", "transparent"),
    backgroundColor: "transparent",
    textAlign: "left",
    cursor: "pointer",
    transitionProperty: "background-color, border-color, transform",
    transitionDuration: `${motionTokens.durationFaster}ms`,
    transitionTimingFunction: motionTokens.curveDecelerateMid,
    ":hover": {
      backgroundColor: tokens.colorBrandBackground2,
      ...shorthands.borderColor(tokens.colorBrandStroke2),
      transform: "translateX(2px)",
    },
  },
  ominiRowActive: {
    backgroundColor: tokens.colorBrandBackground2,
    ...shorthands.borderColor(tokens.colorBrandStroke1),
  },
  emptyState: {
    flexWrap: "wrap",
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalL,
    padding: tokens.spacingHorizontalXL,
    borderRadius: tokens.borderRadiusLarge,
    ...shorthands.border("1px", "dashed", tokens.colorBrandStroke2),
    backgroundColor: tokens.colorNeutralBackground2,
  },
  emptyIcon: {
    width: "48px",
    height: "48px",
    borderRadius: tokens.borderRadiusCircular,
    backgroundColor: tokens.colorBrandBackground2,
    color: tokens.colorBrandForeground1,
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    flexShrink: 0,
  },
});

export default function MegaMenu({
  openMenu,
  activeApp,
  onSelectApp,
  onSettings,
  onGoHome,
  onClose,
}: MegaMenuProps) {
  const styles = useStyles();
  const [renderedMenu, setRenderedMenu] = useState(openMenu);
  if (openMenu !== null && openMenu !== renderedMenu) setRenderedMenu(openMenu);
  const isOpen = openMenu !== null;

  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isOpen, onClose]);

  const activeCategory =
    renderedMenu && renderedMenu !== "omini"
      ? MENU_CATEGORIES.find((c) => c.id === renderedMenu) ?? null
      : null;

  const categoryApps: AppDef[] = activeCategory
    ? APPS.filter((a) => a.category === activeCategory.id)
    : [];

  function handlePick(id: AppId) {
    onSelectApp(id);
    onClose();
  }

  return (
    <>
      <BackdropPresence visible={isOpen} unmountOnExit>
        <div className={styles.backdrop} onClick={onClose} aria-hidden="true" />
      </BackdropPresence>

      <MegaMenuPresence visible={isOpen} unmountOnExit>
        <div className={styles.panelWrap} role="dialog" aria-label="应用菜单">
          <div className={styles.inner}>
            {/* Header row */}
            <div className={styles.header}>
              <div className={styles.headerLeft}>
                <Subtitle1>
                  {renderedMenu === "omini" ? "全部服务" : activeCategory?.label}
                </Subtitle1>
                <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                  {renderedMenu === "omini"
                    ? "按分类选择应用"
                    : activeCategory?.description}
                </Caption1>
              </div>
              <div className={styles.headerActions}>
                {renderedMenu === "omini" && (
                  <Button appearance="subtle" size="small" icon={<Settings20Regular />} onClick={onSettings}>
                    设置
                  </Button>
                )}
                <Button
                  appearance="subtle"
                  size="small"
                  icon={<Home20Regular />}
                  onClick={() => {
                    onGoHome();
                    onClose();
                  }}
                >
                  工作台
                </Button>
                <Button
                  appearance="subtle"
                  size="small"
                  icon={<Dismiss20Regular />}
                  aria-label="关闭菜单"
                  onClick={onClose}
                />
              </div>
            </div>

            {/* Body: Omini overview vs single category matrix */}
            {renderedMenu === "omini" ? (
              <div className={styles.ominiColumns}>
                {MENU_CATEGORIES.map((cat, catIdx) => {
                  const items = APPS.filter((a) => a.category === cat.id);
                  return (
                    <StaggerItem key={cat.id} delay={catIdx * 35}>
                      <div className={styles.ominiColumn}>
                        <div className={styles.ominiCategoryHeader}>
                          <span>{cat.label}</span>
                          <span>{items.length}</span>
                        </div>
                        {items.length === 0 ? (
                          <Caption1 style={{ color: tokens.colorNeutralForeground3, padding: "6px 8px" }}>
                            MCP 和 AI 工具尚未上线
                          </Caption1>
                        ) : (
                          items.map((app) => {
                            const selected = activeApp === app.id;
                            return (
                              <button
                                key={app.id}
                                type="button"
                                className={mergeClasses(
                                  styles.ominiRowBtn,
                                  selected && styles.ominiRowActive,
                                )}
                                onClick={() => handlePick(app.id)}
                              >
                                <span
                                  style={{
                                    color: tokens.colorBrandForeground1,
                                    display: "inline-flex",
                                  }}
                                >
                                  <AppIcon name={app.icon} size={20} />
                                </span>
                                <div style={{ display: "flex", flexDirection: "column", minWidth: 0 }}>
                                  <Text weight="semibold" size={300}>
                                    {app.name}
                                  </Text>
                                  <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                                    {app.subtitle}
                                  </Caption1>
                                </div>
                              </button>
                            );
                          })
                        )}
                      </div>
                    </StaggerItem>
                  );
                })}
              </div>
            ) : categoryApps.length > 0 ? (
              <div className={styles.grid}>
                {categoryApps.map((app, idx) => {
                  const selected = activeApp === app.id;
                  return (
                    <StaggerItem key={`${renderedMenu}-${app.id}`} delay={idx * 40}>
                      <button
                        type="button"
                        className={mergeClasses(styles.tile, selected && styles.tileActive)}
                        onClick={() => handlePick(app.id)}
                      >
                        <div
                          className={mergeClasses(
                            styles.tileIconBox,
                            selected && styles.tileIconBoxActive,
                          )}
                        >
                          <AppIcon name={app.icon} size={22} />
                        </div>
                        <div className={styles.tileBody}>
                          <div className={styles.tileTitleRow}>
                            <Text className={styles.tileTitle}>{app.name}</Text>
                            {app.tag && (
                              <Badge appearance="tint" color="brand" size="small">
                                {app.tag}
                              </Badge>
                            )}
                          </div>
                          <Caption1 className={styles.tileDesc}>{app.description}</Caption1>
                        </div>
                      </button>
                    </StaggerItem>
                  );
                })}
              </div>
            ) : (
              <StaggerItem delay={30}>
                <div className={styles.emptyState}>
                  <div className={styles.emptyIcon}>
                    <Sparkle24Regular />
                  </div>
                  <div style={{ display: "flex", flexDirection: "column", gap: 4, flex: "1 1 200px" }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <Subtitle2>智能与 MCP 编排</Subtitle2>
                      <Badge appearance="tint" color="brand" size="small">
                        规划中
                      </Badge>
                    </div>
                    <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                      后续将支持管理本地 MCP 服务、查看 AI 工具和编排多步工作流。
                    </Caption1>
                  </div>
                  <Button
                    appearance="subtle"
                    icon={<ArrowRight16Regular />}
                    iconPosition="after"
                    onClick={() => {
                      onGoHome();
                      onClose();
                    }}
                  >
                    返回工作台
                  </Button>
                </div>
              </StaggerItem>
            )}
          </div>
        </div>
      </MegaMenuPresence>
    </>
  );
}
