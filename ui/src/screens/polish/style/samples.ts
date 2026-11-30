// One spoken sentence per category, written out once per style so the
// difference between styles is visible on the same words. Static strings: no
// model call. Styles change how text sounds, never what it says, so every
// line keeps the same facts.

import type { StyleCategory, StyleTone } from "./types";

export interface CategorySample {
  spoken: string;
  typed: Partial<Record<StyleTone, string>>;
}

export const STYLE_SAMPLES: Record<StyleCategory, CategorySample> = {
  personal: {
    spoken: "hey you still up for dinner tonight i can bring dessert",
    typed: {
      auto: "Hey, you still up for dinner tonight? I can bring dessert.",
      formal: "Hi, are you still available for dinner tonight? I can bring dessert.",
      casual: "Hey, you still up for dinner tonight? I can bring dessert",
      veryCasual: "hey you still up for dinner tonight? i can bring dessert",
    },
  },
  work: {
    spoken: "so the release is ready we can ship it friday if qa signs off",
    typed: {
      auto: "The release is ready. We can ship it Friday if QA signs off.",
      formal: "The release is ready. We can ship it on Friday, pending QA sign-off.",
      casual: "Release is ready, we can ship it Friday if QA signs off",
      excited: "The release is ready! We can ship it Friday if QA signs off!",
    },
  },
  email: {
    spoken: "hi sam thanks for the notes ill send the updated deck by thursday",
    typed: {
      auto: "Hi Sam, thanks for the notes. I'll send the updated deck by Thursday.",
      formal: "Hi Sam,\n\nThank you for the notes. I will send the updated deck by Thursday.",
      casual: "Hi Sam, thanks for the notes, I'll send the updated deck by Thursday",
      excited: "Hi Sam, thanks for the notes! I'll send the updated deck by Thursday!",
    },
  },
  other: {
    spoken: "gonna need to book the flights and renew my passport this week",
    typed: {
      auto: "Gonna need to book the flights and renew my passport this week.",
      formal: "I need to book the flights and renew my passport this week.",
      casual: "Gonna need to book the flights and renew my passport this week",
      excited: "Gonna need to book the flights and renew my passport this week!",
    },
  },
};

/** The typed line for a style, falling back to Match my tone for a style the row does not offer. */
export function sampleFor(category: StyleCategory, tone: StyleTone): string {
  const s = STYLE_SAMPLES[category];
  return s.typed[tone] ?? s.typed.auto ?? s.spoken;
}
