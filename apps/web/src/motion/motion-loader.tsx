"use client";

/* GSAP, Lenis and Motion load after hydration so they stay out of the initial JS budget. */

import dynamic from "next/dynamic";

export const MotionLoader = dynamic(() => import("./motion-layer"), { ssr: false });
