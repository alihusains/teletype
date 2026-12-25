# Market research: local-first AI voice dictation

Date: 2026-12-25
Purpose: evidence base for the Teletype business model.
Method: public pricing and feature pages read on 2026-12-24/25, plus three
independent comparison articles published in December 2026. Every price below
is the vendor's published price. Where a figure is our own arithmetic, it is
marked **estimated**.

## 1. The niche, in one paragraph

Voice dictation became a real category because speaking (~150 wpm) beats typing
(~40 wpm). The category split in two. **Cloud-first** tools (Wispr Flow, Aqua,
Typeless, Willow) sell accuracy, speed and cross-device reach, and charge
$10-$30 a month. **Local-first** tools (Superwhisper, MacWhisper, VoiceInk,
Spokenly) sell privacy and ownership, and mostly charge once. The cloud tools
make the most revenue; the local tools own the trust argument. Teletype sits in
the second group and is the only one that is MIT-licensed, cross-platform and
feature-complete on the dictation side.

## 2. Competitor table (published prices, checked 2026-12-24/25)

| Product | Platforms | Free tier | Paid | Where audio is processed |
|---|---|---|---|---|
| **Superwhisper** | macOS, Windows, Linux, iOS, Android (Android cloud-only) | Unlimited dictation with local Whisper; 2 non-AI modes; 3,000-word Pro trial | Pro $8.49/mo, $84.99/yr, **$249.99 lifetime** | Local or cloud, user's choice |
| **Wispr Flow** | macOS, Windows, Linux (since 2026-12-16), iOS, iPad, Android | 2,000 words/week | Pro $15/mo, $144/yr | Cloud only |
| **Aqua Voice** | Mac, Windows, iOS, Android | 2,000 words + 3 meetings | Pro $12/mo ($10 annual), Max $24/mo | Cloud |
| **Typeless** | macOS, Windows, Linux, iOS, Android | Free tier | Pro $30/mo or $12/mo annual; Ultra $200/mo | Cloud |
| **Willow Voice** | Mac (per the round-up) | Unlimited dictation | $12/user/mo annual | Cloud |
| **MacWhisper** | macOS, iPhone | Free file transcription + basic dictation | Pro **€64-69 once**; App Store version sells IAP $6.99-$79.99 | Local |
| **VoiceInk** | macOS 15+ | 7-day trial, or build the open source yourself | **$25 / $39 / $49 once** for 1 / 2 / 3 Macs; $169 for 10 | Local |
| **Spokenly** | macOS | Free local dictation | BYO cloud keys | Local + BYOK |
| **Oreen** | macOS, Windows, iPhone | 2,000 words/week | $2.99/mo or $24.99/yr; $59.99 lifetime | Cloud |
| **Teletype (today)** | macOS (supported), Windows (untested) | Everything, forever, MIT | None | Local only |

## 3. What the prices tell us

- **Monthly anchors:** $8.49 (Superwhisper), $12 (Aqua annual, Willow, Wispr
  annual), $15 (Wispr monthly), $30 (Typeless monthly).
- **Yearly anchors:** $84.99, $144, $168.
- **One-time anchors:** $25-$49 (VoiceInk), €64-69 (MacWhisper), $249.99
  (Superwhisper lifetime).
- **Free tiers are generous everywhere.** Superwhisper gives unlimited local
  dictation at $0. Wispr gives 2,000 words a week. Nobody charges for basic
  dictation any more.

### 3.1 The cheap end of the market (checked 2026-12-25)

The headline apps are not the cheapest. A second tier of small sellers
undercuts all of them, and those are the prices a buyer compares us with:

| Product | Cheapest paid plan | Billing | Source strength |
|---|---|---|---|
| **Oreen** | $2.99/mo or $24.99/yr | Subscription | Vendor comparison table, 2026-12-24 |
| **KeycoBoard** | $3.99/mo, $29.99/yr | Subscription (cloud) | Round-up table, 2026-04 |
| **Ratschn** | €4/mo, €29/yr | Subscription (local) | Round-up table, 2026-04 |
| **WhisperJot** | $5/mo local, $99 Pro | Subscription | Round-up table, 2026-04 |
| **Superwhisper** | $8.49/mo, $84.99/yr | Subscription | Vendor page, 2026-12-25 |
| **VoiceInk** | $25 once, 1 Mac | One-time | Vendor page, 2026-12-25 |
| **Whisper Notes** | $14 once | One-time | Round-up table, 2026-04 |
| **Apple Dictation** | $0 | Built in | Apple |

**The lowest subscription in the category is $2.99 a month (Oreen), and the
lowest yearly plan is $24.99.** Oreen is cloud-only and metered, so a local-first
product at the same price is a straight upgrade for a privacy buyer.

Conclusion: Teletype cannot charge for dictation. It can charge for advanced
work and for convenience. Owner decision, 2026-12-25: **price at the bottom of
the market, sold as a subscription (SaaS), with no lifetime licence.** See
§3.2.

### 3.2 Price decision (frozen 2026-12-25)

| Plan | Monthly | Yearly | What it adds |
|---|---|---|---|
| Free | $0 | $0 | Today's whole app: dictation, cleanup, dictionary, AutoText, history, insights, basic local polish. No account. No network calls. |
| **Pro** | **$2.99** | **$23.99** | Signed builds and updates, premium local polish, per-app style routing and the learning loop, Command Mode, batch file transcription, priority support. |
| **Pro + Cloud** | **$5.99** | **$49.99** | Pro, plus a monthly allowance of metered cloud polish. Text only, never audio. |

Why this shape:

- **It matches the cheapest subscription in the market ($2.99) and is $1 under
  Oreen's yearly plan.** Nobody can say we are the expensive choice.
- **It is the only subscription in the category that is local-first at this
  price.** The $2.99 rival is cloud and metered; the local rivals charge once
  and then fund nothing.
- **Subscription, not lifetime.** Builds, notarization, updates, support and
  cloud minutes are ongoing costs. A one-time price funds nine months of them.
  It is also what "SaaS-based product" means: an account, a server-side
  entitlement, monthly or yearly billing.

Known cost risk: at $2.99, a card fee near $0.36 per charge (2.9% + 30c) takes
about 12% of monthly revenue, against about 5% on the yearly plan. That is why
the yearly plan is the default button on the pricing page. Keep that fee in
mind before ever discounting below $2.99.

## 4. Feature gaps we can sell into

| Gap | Who has it | Teletype state |
|---|---|---|
| Local-first on **both** Mac and Windows | Superwhisper only | Windows compiles; no hardware evidence |
| Open source (auditable) | VoiceInk, Spokenly (partial) | MIT, full |
| One-time licence that covers both OSes | VoiceInk is Mac-only; Superwhisper lifetime is $249.99 | Nothing to sell yet |
| Per-app style routing and a learning loop | Superwhisper (Modes), Wispr (Styles) | Built (`personalization/`, `edit_watch.rs`, bandit) |
| Command Mode (voice → action) | Wispr (Pro), Superwhisper (custom modes) | Built; Windows blocked by `needle_stub` |
| Meeting notes | Superwhisper Meetings, Wispr Notetaker, MacWhisper | Not built (Notetaker exists as a notes store, not meeting capture) |
| 100+ languages | Everyone | English-first. **Real gap** |
| Live transcript while speaking | Everyone | Not built (measured and rejected for Parakeet) |
| iOS / Android | Everyone | Not built |

Sellable today: per-app styles, learning loop, Command Mode, local-only
privacy, cross-platform licence, batch file transcription (`transcribe_file`
exists).

## 5. Privacy as a selling point, and its limits

Privacy is the strongest non-price differentiator, but it is not exclusive any
more: Superwhisper runs local models and holds SOC 2 Type II; Wispr offers BAAs
on higher tiers. "We are private" no longer wins alone.

What still wins:

1. **Verifiable** privacy. MIT + no analytics dependency means a skeptic can
   check the claim. Superwhisper's local mode also sends nothing, but you must
   trust a closed binary.
2. **No account.** Teletype needs no sign-up. Every rival has one.
3. **No word meter.** No rival's free tier is unmetered except Superwhisper's
   local mode.

Risk: adding a licence check weakens claim 1 and 2 slightly. The mitigation is
in `2026-12-25-revenuecat-integration.md`: one anonymous call, free tier never
calls, and the check is documented in the README.

## 6. Buyer segments, ranked by fit

1. **Privacy-bound professionals** (legal, medical, finance, journalism). They
   already pay for tools, and they cannot use cloud dictation. Highest
   willingness to pay, smallest segment.
2. **Developers and technical writers** who dictate into editors and terminals.
   Price-sensitive, tolerate rough edges, value open source. This is Teletype's
   current audience.
3. **Non-native English speakers writing in English.** Large, underserved, and
   blocked by our English-first models. Do not target yet.
4. **Teams.** Real money, but needs admin tooling. Later.

## 7. Positioning statement (draft, not published)

> Teletype is the open-source dictation app that never sends your voice
> anywhere. It runs the same local models on a Mac and a PC, keeps a searchable
> archive of everything you said, and costs less than a year of the cloud
> alternatives.

This is honest if Windows is verified first. Until then, drop the "on a PC"
clause.

## 8. Sizing (**all estimated**)

Public data on install counts is not available for these apps, so this is
arithmetic on stated assumptions, not a forecast:

- A niche desktop utility with a public GitHub repo and a launch post can
  expect ~5,000-20,000 downloads in year one. **Estimated.**
- Free-to-paid conversion for a generous free tier is typically 1-5%.
  **Estimated**, industry rule of thumb.
- At 10,000 downloads, 3% conversion and a $45 average order value, revenue is
  ~$13,500 in year one. **Estimated.**
- Cost of goods: $99/year Apple Developer Program, plus $0 per free user. Cloud
  polish is the only per-use cost, and it is opt-in.

The plan is viable as a side business, not as a salary, until Windows and
languages are real.

## 9. What the research could not establish

- Real revenue of any competitor. No vendor publishes it.
- Churn on the $8.49 and $15 monthly plans.
- Whether lifetime licences cannibalise subscriptions (VoiceInk and
  Superwhisper both sell both, which suggests they do not hurt).
- Windows demand specifically. The Windows-first dictation market is served by
  Dragon and Windows' own voice typing, both weak, so the opening is real but
  unmeasured.
