import {
  createMotionComponent,
  createPresenceComponent,
  motionTokens,
} from "@fluentui/react-components";

/**
 * Fluent 2 motion primitives built on `@fluentui/react-components`'s native
 * Web Animations API motion system (`createPresenceComponent`, `createMotionComponent`,
 * and `motionTokens`).
 */

/** Smooth drop-down reveal for the Azure-style Mega Menu panel. */
export const MegaMenuPresence = createPresenceComponent({
  enter: {
    keyframes: [
      { opacity: 0, transform: "translateY(-12px) scaleY(0.98)" },
      { opacity: 1, transform: "translateY(0) scaleY(1)" },
    ],
    duration: motionTokens.durationNormal,
    easing: motionTokens.curveDecelerateMax,
  },
  exit: {
    keyframes: [
      { opacity: 1, transform: "translateY(0) scaleY(1)" },
      { opacity: 0, transform: "translateY(-8px) scaleY(0.99)" },
    ],
    duration: motionTokens.durationFast,
    easing: motionTokens.curveAccelerateMid,
  },
});

/** Soft fade for the modal scrim behind an open Mega Menu. */
export const BackdropPresence = createPresenceComponent({
  enter: {
    keyframes: [{ opacity: 0 }, { opacity: 1 }],
    duration: motionTokens.durationFast,
    easing: motionTokens.curveDecelerateMid,
  },
  exit: {
    keyframes: [{ opacity: 1 }, { opacity: 0 }],
    duration: motionTokens.durationFaster,
    easing: motionTokens.curveAccelerateMid,
  },
});

/** Entrance transition for top-level views (OA Home <-> App Panel). */
export const PageEnter = createMotionComponent({
  keyframes: [
    { opacity: 0, transform: "translateY(12px)" },
    { opacity: 1, transform: "translateY(0)" },
  ],
  duration: motionTokens.durationGentle,
  easing: motionTokens.curveDecelerateMax,
  fill: "both",
});

/** Staggered entrance for cards, tiles, and list items. */
export const StaggerItem = createMotionComponent<{ delay?: number }>(({ delay = 0 }) => ({
  keyframes: [
    { opacity: 0, transform: "translateY(10px) scale(0.98)" },
    { opacity: 1, transform: "translateY(0) scale(1)" },
  ],
  duration: motionTokens.durationNormal,
  delay,
  easing: motionTokens.curveDecelerateMax,
  fill: "both",
}));

/** Presence reveal for dynamic status banners, alerts, hash results, and previews. */
export const RevealPresence = createPresenceComponent({
  enter: {
    keyframes: [
      { opacity: 0, transform: "translateY(6px) scale(0.985)" },
      { opacity: 1, transform: "translateY(0) scale(1)" },
    ],
    duration: motionTokens.durationNormal,
    easing: motionTokens.curveDecelerateMax,
  },
  exit: {
    keyframes: [
      { opacity: 1, transform: "translateY(0) scale(1)" },
      { opacity: 0, transform: "translateY(4px) scale(0.99)" },
    ],
    duration: motionTokens.durationFaster,
    easing: motionTokens.curveAccelerateMid,
  },
});
