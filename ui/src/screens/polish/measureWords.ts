// Word counting for the compare and preview views (Try it tab and the
// PolishPlayground). Moved here from the retired StylesScreen.tsx (P3-3).

export function countWords(text: string): number {
  const trimmed = text.trim();
  return trimmed ? trimmed.split(/\s+/).length : 0;
}

export interface WordDelta {
  words: number;
  /** Positive when the output is shorter than the seed, in percent. */
  percent: number;
  label: string;
}

/** The measurable line under a compared output: words, and the change vs. the original. */
export function measureWords(input: string, output: string): WordDelta {
  const from = countWords(input);
  const words = countWords(output);
  if (from === 0) {
    return {
      words,
      percent: 0,
      label: words === 0 ? "same length as the original" : "no original to measure against",
    };
  }
  const percent = Math.round(((from - words) / from) * 100);
  let label = "same length as the original";
  if (percent > 0) label = `shorter by ${percent}%`;
  else if (percent < 0) label = `longer by ${Math.abs(percent)}%`;
  return { words, percent, label };
}
