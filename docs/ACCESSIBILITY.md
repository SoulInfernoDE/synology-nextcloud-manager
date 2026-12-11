# Accessibility and ease of use

[Deutsch](ACCESSIBILITY.de.md)

The manager is made for people who are not administrators. This page lists
what was checked for version 0.1 and what is still open.

## Language

- Every text comes from the Fluent catalogs in `locales/`. English is the base
  and fallback, German is complete (`node tools/check-i18n.mjs` checks both).
- Findings say what is wrong, **why it matters** and what the fix does, in
  short sentences without jargon. Technical values (current and recommended)
  are shown next to the text, not instead of it.
- German uses the polite form (“Sie”) throughout.

## Guidance

- The overview starts with a traffic light and one sentence: everything fine,
  something to look at, or a problem.
- Every change shows a preview first and can be undone; dangerous changes
  are marked and need the password again.
- The installation wizard asks one thing per step, offers a recommended
  choice and checks the inputs before the next step.
- Long jobs show each step with its state, and a failed job can be resumed.

## Keyboard and screen readers

- All actions are buttons or links and can be reached with the keyboard; the
  focus is always visible (`:focus-visible` ring).
- Dialogs move the focus inside, keep it there, close with Escape and return
  the focus to the button that opened them.
- Errors are announced (`role="alert"`), short messages are polite
  (`role="status"`), invalid fields carry `aria-invalid` and have a hint next to them.
- Icons are decorative (`aria-hidden`) or have a label; the traffic light
  also has text, so colour is never the only signal.
- The QR code for pairing is always shown with the code as text.

## Colour and motion

- Light and dark theme; both follow DSM or the system by default.
- Contrast of text and status colours against their backgrounds was measured
  at 4.9:1 or more (WCAG 2.2 AA) in both themes.
- `prefers-reduced-motion` switches animations off.

## Layout

- The layout works from 360 px width (phone) up; the navigation moves above
  the content on narrow screens. Buttons are at least 40 px high.

## Open

- No test with a screen reader on a real Android device yet.
- The DSM window inherits DSM's own frame, which is outside the manager's
  control.
