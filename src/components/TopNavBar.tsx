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
import { isTauri } from "@tauri-apps/api/core";
import { BRAND } from "../lib/brand";
import logo from "../assets/logo.svg";
import {
  Button,
  Text,
  Tooltip,
  makeStyles,
  mergeClasses,
  motionTokens,
  shorthands,
  tokens,
} from "@fluentui/react-components";
import {
  ChevronDown12Regular,
  GridDots24Filled,
  Settings20Regular,
  Home20Regular,
  Sparkle16Regular,
} from "@fluentui/react-icons";
import { MENU_CATEGORIES } from "../apps/catalog";
import type { AppId, TopMenuId } from "../apps/types";

export interface TopNavBarProps {
  /** Currently open mega-menu id, or null if collapsed. */
  openMenu: TopMenuId | null;
  /** Currently active app id, or null when on the OA Welcome Home. */
  activeApp: AppId | null;
  /** Active local transfer URL, if File Transport is currently running. */
  transferSummary: string | null;
  onToggleMenu: (menu: TopMenuId) => void;
  onSettings: () => void;
  onGoHome: () => void;
  onSelectApp: (id: AppId) => void;
}

const isMacDesktop =
  isTauri() && typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent || navigator.platform);
export const headerHeight = isMacDesktop ? 76 : 48;

const useStyles = makeStyles({
  header: {
    position: "sticky",
    top: 0,
    zIndex: 1000,
    flexShrink: 0,
    boxShadow: tokens.shadow4,
  },
  titleBar: {
    height: "28px",
    backgroundColor: tokens.colorBrandBackground,
  },
  bar: {
    whiteSpace: "nowrap",
    "@media (max-width: 840px)": {
      padding: "0 4px",
      "& nav svg": { display: "none" },
      "& nav button": { padding: "0 6px", gap: 0 },
    },
    "@media (max-width: 620px)": {
      "& nav button": { padding: "0 5px" },
    },
    "@media (max-width: 455px)": {
      "& nav button": { padding: "0 3px" },
    },
    height: "48px",
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    padding: `0 ${tokens.spacingHorizontalM}`,
    backgroundColor: tokens.colorBrandBackground,
    color: tokens.colorNeutralForegroundOnBrand,
    userSelect: "none",
  },
  leftGroup: {
    display: "flex",
    alignItems: "center",
    height: "100%",
    minWidth: 0,
    overflowX: "auto",
    scrollbarWidth: "none",
    gap: "2px",
  },
  ominiButton: {
    height: "36px",
    width: "36px",
    minWidth: "36px",
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    borderRadius: tokens.borderRadiusMedium,
    ...shorthands.border("none"),
    backgroundColor: "transparent",
    color: tokens.colorNeutralForegroundOnBrand,
    cursor: "pointer",
    transitionProperty: "background-color, transform",
    transitionDuration: `${motionTokens.durationFast}ms`,
    transitionTimingFunction: motionTokens.curveDecelerateMid,
    ":hover": {
      backgroundColor: "rgba(255, 255, 255, 0.14)",
    },
    ":active": {
      transform: "scale(0.94)",
    },
  },
  ominiButtonOpen: {
    backgroundColor: "rgba(255, 255, 255, 0.22)",
  },
  divider: {
    "@media (max-width: 840px)": { display: "none" },
    width: "1px",
    height: "20px",
    backgroundColor: "rgba(255, 255, 255, 0.24)",
    margin: `0 ${tokens.spacingHorizontalS}`,
  },
  wordmark: {
    marginInline: "-10px",
  },
  brandTitle: {
    "@media (max-width: 455px)": { display: "none" },
    display: "inline-flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalXS,
    height: "36px",
    padding: `0 ${tokens.spacingHorizontalS}`,
    marginRight: tokens.spacingHorizontalS,
    borderRadius: tokens.borderRadiusMedium,
    ...shorthands.border("none"),
    backgroundColor: "transparent",
    color: tokens.colorNeutralForegroundOnBrand,
    fontWeight: tokens.fontWeightSemibold,
    fontSize: tokens.fontSizeBase300,
    letterSpacing: "0.01em",
    cursor: "pointer",
    transitionProperty: "background-color",
    transitionDuration: `${motionTokens.durationFast}ms`,
    ":hover": {
      backgroundColor: "rgba(255, 255, 255, 0.12)",
    },
  },
  navItems: {
    display: "flex",
    alignItems: "center",
    height: "100%",
    gap: "2px",
  },
  menuTrigger: {
    position: "relative",
    height: "36px",
    padding: `0 ${tokens.spacingHorizontalM}`,
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    borderRadius: tokens.borderRadiusMedium,
    ...shorthands.border("none"),
    backgroundColor: "transparent",
    color: tokens.colorNeutralForegroundOnBrand,
    fontSize: tokens.fontSizeBase300,
    fontWeight: tokens.fontWeightMedium,
    cursor: "pointer",
    transitionProperty: "background-color, transform",
    transitionDuration: `${motionTokens.durationFast}ms`,
    transitionTimingFunction: motionTokens.curveDecelerateMid,
    ":hover": {
      backgroundColor: "rgba(255, 255, 255, 0.14)",
    },
    ":active": {
      transform: "scale(0.97)",
    },
  },
  menuTriggerOpen: {
    backgroundColor: "rgba(255, 255, 255, 0.22)",
  },
  chevron: {
    display: "inline-flex",
    alignItems: "center",
    opacity: 0.85,
    transitionProperty: "transform",
    transitionDuration: `${motionTokens.durationFast}ms`,
    transitionTimingFunction: motionTokens.curveDecelerateMax,
  },
  chevronOpen: {
    transform: "rotate(180deg)",
  },
  rightGroup: {
    flexShrink: 0,
    "@media (max-width: 620px)": { "& > button:not([aria-label])": { display: "none" } },
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalS,
  },
  livePill: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    padding: "4px 10px",
    borderRadius: tokens.borderRadiusCircular,
    backgroundColor: "rgba(255, 255, 255, 0.16)",
    color: tokens.colorNeutralForegroundOnBrand,
    ...shorthands.border("1px", "solid", "rgba(255, 255, 255, 0.26)"),
    cursor: "pointer",
    fontSize: tokens.fontSizeBase200,
    transitionProperty: "background-color",
    transitionDuration: `${motionTokens.durationFast}ms`,
    ":hover": {
      backgroundColor: "rgba(255, 255, 255, 0.24)",
    },
  },
  liveDot: {
    width: "7px",
    height: "7px",
    borderRadius: tokens.borderRadiusCircular,
    backgroundColor: tokens.colorPaletteLightGreenForeground1,
    boxShadow: "0 0 0 2px rgba(255,255,255,0.35)",
  },
  homeButton: {
    color: tokens.colorNeutralForegroundOnBrand,
    ":hover": {
      backgroundColor: "rgba(255, 255, 255, 0.14)",
      color: tokens.colorNeutralForegroundOnBrand,
    },
  },
});

export default function TopNavBar({
  openMenu,
  activeApp,
  transferSummary,
  onToggleMenu,
  onSettings,
  onGoHome,
  onSelectApp,
}: TopNavBarProps) {
  const styles = useStyles();
  return (
    <header className={styles.header} role="banner">
      {isMacDesktop && <div className={styles.titleBar} data-tauri-drag-region />}
      <div className={styles.bar} data-tauri-drag-region style={isMacDesktop ? { paddingLeft: 0 } : undefined}>
        <div className={styles.leftGroup}>
          <Tooltip content={`${BRAND.org.name} 菜单 — 全部服务`} relationship="label" positioning="below">
            <button
              type="button"
              aria-label={`${BRAND.org.name} 菜单 — 全部服务`}
              aria-expanded={openMenu === "omini"}
              className={mergeClasses(
                styles.ominiButton,
                openMenu === "omini" && styles.ominiButtonOpen,
              )}
              onClick={() => onToggleMenu("omini")}
            >
              <GridDots24Filled aria-hidden="true" />
            </button>
          </Tooltip>

          <button
            type="button"
            className={styles.brandTitle}
            onClick={onGoHome}
            title={`返回 ${BRAND.product.name} 工作台`}
          >
            <img className={styles.wordmark} src={logo} alt={BRAND.org.name} width={64} height={24} />
            <span>{BRAND.product.name.replace(`${BRAND.org.name} `, "")}</span>
          </button>

          <span className={styles.divider} aria-hidden="true" />

          <nav className={styles.navItems} aria-label="应用分类">
            {MENU_CATEGORIES.map((cat) => {
              const isOpen = openMenu === cat.id;
              return (
                <button
                  key={cat.id}
                  type="button"
                  aria-expanded={isOpen}
                  className={mergeClasses(styles.menuTrigger, isOpen && styles.menuTriggerOpen)}
                  onClick={() => onToggleMenu(cat.id)}
                >
                  {cat.id === "intelligence" && <Sparkle16Regular />}
                  <span>{cat.label}</span>
                  <span className={mergeClasses(styles.chevron, isOpen && styles.chevronOpen)}>
                    <ChevronDown12Regular />
                  </span>
                </button>
              );
            })}
          </nav>
        </div>

        <div className={styles.rightGroup}>
          {isTauri() && transferSummary && (
            <button
              type="button"
              className={styles.livePill}
              onClick={() => onSelectApp("file-transfer")}
              title={`局域网传输 · ${transferSummary}`}
            >
              <span className={styles.liveDot} />
              <Text size={200} style={{ color: "inherit" }}>
                传输服务已开启
              </Text>
            </button>
          )}

          {activeApp !== null && (
            <Button
              appearance="subtle"
              size="small"
              icon={<Home20Regular />}
              className={styles.homeButton}
              onClick={onGoHome}
            >
              工作台
            </Button>
          )}

          <Tooltip content="设置" relationship="label" positioning="below">
            <Button appearance="subtle" aria-label="设置" icon={<Settings20Regular />}
              className={styles.homeButton} onClick={onSettings} />
          </Tooltip>
        </div>
      </div>
    </header>
  );
}
