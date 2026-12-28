// Teletype Pro: the page that answers "what do I get, and why pay?".
//
// Three rules it keeps:
// 1. Free is shown first and shown fully. A visitor has to see that the daily
//    job is already done for them, or the Pro column reads as a ransom note.
// 2. Every Pro line is a feature the app actually gates (`FEATURE_TABLE` via
//    `useFeatureAccess`), so nothing here is a promise. Rows that are not
//    built yet are labelled "in development" instead of sold.
// 3. Each feature says how to use it, and the button goes to the screen where
//    it lives. The price and the checkout are `ProSection`, the same component
//    Settings → System shows, so there is one paywall and one place to pay.

import { useRef } from "react";
import "./proScreen.css";

import { Icon, type IconName } from "../components/Icon";
import { ProSection } from "../settings/ProSection";
import { navigateTo } from "../lib/useTauriEvent";
import { useFeatureAccess } from "../lib/featureAccess";

interface FreeFeature {
  icon: IconName;
  name: string;
  line: string;
  how: string;
}

// Rows from the Free half of FEATURE_TABLE, in the order a new user meets them.
const FREE_FEATURES: FreeFeature[] = [
  {
    icon: "mic",
    name: "Dictation",
    line: "Speak in any app. The text lands at your cursor, on this Mac.",
    how: "Hold your shortcut, talk, release.",
  },
  {
    icon: "sparkles",
    name: "Cleanup",
    line: "Filler words, punctuation and casing, fixed as you speak.",
    how: "On by default. No setup.",
  },
  {
    icon: "dictionary",
    name: "Dictionary",
    line: "Your names and terms, spelled the way you write them.",
    how: "Add a word once in Dictionary.",
  },
  {
    icon: "autotext",
    name: "AutoText",
    line: "Say a short phrase, get the long text you saved before.",
    how: "Add a rule in AutoText.",
  },
  {
    icon: "clock",
    name: "History",
    line: "Every take with its text, kept on this Mac.",
    how: "Open History on Home.",
  },
  {
    icon: "insights",
    name: "Insights",
    line: "How much you dictated and what it fixed for you.",
    how: "Open Insights in the sidebar.",
  },
];

export default function ProScreen() {
  const plansRef = useRef<HTMLDivElement | null>(null);
  const freeRef = useRef<HTMLDivElement | null>(null);
  const access = useFeatureAccess();
  const isPro = access.access.tier !== "free";

  const scrollTo = (el: HTMLElement | null) =>
    el?.scrollIntoView({ behavior: "smooth", block: "start" });

  return (
    <div className="tt-pro">
      {/* ---------- Hero ---------- */}
      <section className="tt-pro-hero" aria-labelledby="tt-pro-title">
        <p className="tt-pro-eyebrow">Teletype Pro</p>
        <h1 className="tt-pro-title" id="tt-pro-title">
          Pay for the <em>speed</em>, not for the basics.
        </h1>
        <p className="tt-pro-lede">
          Free does the whole job: dictation, cleanup, your dictionary, AutoText, history
          and insights, with no account, no word limit and no network. Pro adds the two
          things that make a working day faster: speaking actions instead of typing them,
          and a loop that learns from the edits you already make. Audio never leaves this
          Mac on either plan.
        </p>

        <div className="tt-pro-cta-row">
          {isPro ? (
            <button
              type="button"
              className="tt-pro-cta ghost"
              onClick={() => scrollTo(plansRef.current)}
            >
              Pro is active. Manage the plan
            </button>
          ) : (
            <button
              type="button"
              className="tt-pro-cta"
              onClick={() => scrollTo(plansRef.current)}
            >
              Choose Pro · $23.99 a year
              <Icon name="arrow" size={14} />
            </button>
          )}
          <button
            type="button"
            className="tt-pro-cta ghost"
            onClick={() => scrollTo(freeRef.current)}
          >
            See what stays free
          </button>
        </div>

        <p className="tt-pro-fine">
          Yearly saves 33% over monthly. Cancel any time, and the app keeps working on
          Free with your models, history and dictionary untouched.
        </p>
      </section>

      {/* ---------- Free, shown fully ---------- */}
      <section className="tt-pro-section" ref={freeRef} aria-labelledby="tt-pro-free-h">
        <h2 className="tt-pro-h2" id="tt-pro-free-h">
          In Free, forever
        </h2>
        <p className="tt-pro-sub">
          This is not a trial. Every row below is in the Free plan, works offline, and
          needs no account.
        </p>
        <div className="tt-pro-free-grid">
          {FREE_FEATURES.map((f) => (
            <div className="tt-pro-free" key={f.name}>
              <span className="tt-pro-free-icon" aria-hidden>
                <Icon name={f.icon} size={15} />
              </span>
              <span>
                <span className="tt-pro-free-name">{f.name}</span>
                <span className="tt-pro-free-line">{f.line}</span>
                <span className="tt-pro-free-how">How: {f.how}</span>
              </span>
            </div>
          ))}
        </div>
      </section>

      {/* ---------- Pro, with a demo of each ---------- */}
      <section className="tt-pro-section" aria-labelledby="tt-pro-paid-h">
        <h2 className="tt-pro-h2" id="tt-pro-paid-h">
          What Pro adds
        </h2>
        <p className="tt-pro-sub">
          Two features today. Both run on your Mac like the rest of the app.
        </p>

        <div className="tt-pro-cards">
          {/* Command Mode */}
          <article className="tt-pro-card">
            <div className="tt-pro-card-head">
              <span className="tt-pro-free-icon" aria-hidden>
                <Icon name="zap" size={15} />
              </span>
              <h3 className="tt-pro-card-title">Command Mode</h3>
              <span className="tt-pro-badge">
                {access.allowed("command_mode") ? "Unlocked" : "Pro"}
              </span>
            </div>
            <p className="tt-pro-card-line">
              Say the action instead of typing it. Teletype works out the tool, runs it in
              the app in front of you, and tells you what it did.
            </p>

            <div className="tt-demo" aria-label="Command Mode example">
              <span className="tt-demo-spoken">
                <span className="tt-demo-wave" aria-hidden>
                  <i />
                  <i />
                  <i />
                  <i />
                  <i />
                </span>
                “open Safari”
              </span>
              <span className="tt-demo-result">
                <span className="tt-demo-check" aria-hidden>
                  <Icon name="check" size={10} />
                </span>
                <b>Safari</b> opened
              </span>
            </div>

            <p className="tt-pro-card-how">
              How: Open Command Mode, turn on <b>Enable Command Mode</b>, pick a decider
              model, then press your command shortcut and speak.
            </p>
            <div className="tt-pro-card-foot">
              <button
                type="button"
                className="tt-pro-link"
                onClick={() => navigateTo("command-mode")}
              >
                Open Command Mode
                <Icon name="chevron-right" size={12} />
              </button>
            </div>
          </article>

          {/* Learning loop */}
          <article className="tt-pro-card">
            <div className="tt-pro-card-head">
              <span className="tt-pro-free-icon" aria-hidden>
                <Icon name="sparkles" size={15} />
              </span>
              <h3 className="tt-pro-card-title">The learning loop</h3>
              <span className="tt-pro-badge">
                {access.allowed("learning_loop") ? "Unlocked" : "Pro"}
              </span>
            </div>
            <p className="tt-pro-card-line">
              When you fix a word after you dictate, Teletype reads the fix and stops
              making the same one. It is why the text gets cleaner in week two.
            </p>

            <div className="tt-demo" aria-label="Learning loop example">
              <div className="tt-demo-edit">
                <span className="tt-demo-edit-row wrong">
                  <del>Shantanu</del> you there?
                  <span className="tag">heard</span>
                </span>
                <span className="tt-demo-edit-row right">
                  Shivon you there?
                  <span className="tag">your fix</span>
                </span>
                <span className="tt-demo-edit-row">
                  Learned: <b>Shantanu</b> → <b>Shivon</b>
                  <span className="tag">saved</span>
                </span>
              </div>
            </div>

            <p className="tt-pro-card-how">
              How: Open Polish → <b>Learning</b>, turn on <b>Learn from my edits</b>. The
              switches show what it learned and let you forget a rule.
            </p>
            <div className="tt-pro-card-foot">
              <button
                type="button"
                className="tt-pro-link"
                onClick={() => navigateTo("transforms:learning")}
              >
                Open Learning
                <Icon name="chevron-right" size={12} />
              </button>
            </div>
          </article>
        </div>
      </section>

      {/* ---------- Compare ---------- */}
      <section className="tt-pro-section" aria-labelledby="tt-pro-compare-h">
        <h2 className="tt-pro-h2" id="tt-pro-compare-h">
          Free and Pro, side by side
        </h2>
        <p className="tt-pro-sub">
          Rows marked “in development” are not sold yet and will not appear on a plan card
          until they work.
        </p>
        <table className="tt-pro-table">
          <thead>
            <tr>
              <th scope="col">Feature</th>
              <th scope="col" className="col">
                Free
              </th>
              <th scope="col" className="col">
                Pro
              </th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>Dictation and cleanup, unlimited</td>
              <td className="col yes">✓</td>
              <td className="col yes">✓</td>
            </tr>
            <tr>
              <td>Dictionary, AutoText, history, insights</td>
              <td className="col yes">✓</td>
              <td className="col yes">✓</td>
            </tr>
            <tr>
              <td>One file transcribed to text</td>
              <td className="col yes">✓</td>
              <td className="col yes">✓</td>
            </tr>
            <tr>
              <td>
                Small local polish model
                <span className="note">Runs on this Mac</span>
              </td>
              <td className="col yes">✓</td>
              <td className="col yes">✓</td>
            </tr>
            <tr>
              <td>Command Mode</td>
              <td className="col no">—</td>
              <td className="col yes">✓</td>
            </tr>
            <tr>
              <td>The learning loop</td>
              <td className="col no">—</td>
              <td className="col yes">✓</td>
            </tr>
            <tr>
              <td>
                Per-app writing styles
                <span className="note">In development</span>
              </td>
              <td className="col no">—</td>
              <td className="col">In development</td>
            </tr>
            <tr>
              <td>
                Larger local polish models
                <span className="note">In development</span>
              </td>
              <td className="col no">—</td>
              <td className="col">In development</td>
            </tr>
            <tr>
              <td>
                Cloud polish
                <span className="note">Pro + Cloud. Text only, never audio</span>
              </td>
              <td className="col no">—</td>
              <td className="col">Pro + Cloud</td>
            </tr>
          </tbody>
        </table>
      </section>

      {/* ---------- Plans and checkout ---------- */}
      <section
        className="tt-pro-section tt-pro-plan"
        ref={plansRef}
        aria-labelledby="tt-pro-plans-h"
      >
        <h2 className="tt-pro-h2" id="tt-pro-plans-h">
          Choose a plan
        </h2>
        <p className="tt-pro-sub">
          Pay here, inside the app. The card is handled by our payment provider; Teletype
          never sees it.
        </p>
        <ProSection />
      </section>
    </div>
  );
}
