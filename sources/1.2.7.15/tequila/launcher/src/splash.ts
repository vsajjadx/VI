/**
 * Cinematic Apple "Hello"-style Tequila Signature Splash Intro.
 *
 * Uses per-letter SVG stroke-dashoffset calligraphy paths aligned pixel-for-pixel
 * over the real chrome `tequila-logo.png` (560x276):
 *   1. "T" draws first (crossbar -> stem)
 *   2. "e" -> "q" -> "u" -> "i" -> "l" -> "a" write smoothly letter by letter
 *   3. The dot over the "i" taps into place
 *   4. The curved signature underline sweeps underneath in one fluid gesture
 *   5. Fine chrome sparkles settle, then smooth dissolve into the launcher
 *
 * Instant skip on any click or keypress from millisecond 0 — never forced.
 */

let splashPlayed = false

export function playSignatureSplash(
  host: HTMLElement,
  logoUrl: string,
  backdropUrl?: string,
): void {
  if (splashPlayed || document.getElementById('teq-splash')) return
  splashPlayed = true

  const reduceMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
  if (reduceMotion) return

  const splash = document.createElement('div')
  splash.id = 'teq-splash'
  splash.className = 'teq-splash'
  splash.setAttribute('role', 'presentation')
  splash.innerHTML = `
    <div class="teq-splash-backdrop" ${backdropUrl ? `style="background-image:url('${backdropUrl}')"` : ''}></div>
    <div class="teq-splash-vignette"></div>
    <div class="teq-splash-stage">
      <div class="teq-splash-glow" aria-hidden="true"></div>
      <svg class="teq-splash-svg" viewBox="0 0 560 276" width="460" height="227" aria-label="Tequila">
        <defs>
          <mask id="teq-sig-mask" maskUnits="userSpaceOnUse" x="0" y="0" width="560" height="276">
            <rect x="0" y="0" width="560" height="276" fill="black" />
            <!-- 1. T (clean top bar first, then aligned stem underneath) -->
            <path class="sig-stroke sig-t-bar"
              d="M 10 120 Q 106 82 208 58"
              fill="none" stroke="white" stroke-width="28" stroke-linecap="round" pathLength="100" />
            <path class="sig-stroke sig-t-stem"
              d="M 110 92 Q 74 170 36 254"
              fill="none" stroke="white" stroke-width="26" stroke-linecap="round" pathLength="100" />
            <!-- 2. e -->
            <path class="sig-stroke sig-e"
              d="M 108 168 Q 146 154 152 134 Q 154 118 134 128 Q 96 152 102 186 Q 108 206 146 184 L 170 164"
              fill="none" stroke="white" stroke-width="28" stroke-linecap="round" stroke-linejoin="round" pathLength="100" />
            <!-- 3. q (loop then razor-tight stem so zero underline leaks at the crossing) -->
            <path class="sig-stroke sig-q"
              d="M 228 116 Q 204 108 182 142 Q 166 172 186 178 Q 208 172 242 108"
              fill="none" stroke="white" stroke-width="26" stroke-linecap="round" stroke-linejoin="round" pathLength="100" />
            <path class="sig-stroke sig-q-stem"
              d="M 244 106 Q 211 178 188 256"
              fill="none" stroke="white" stroke-width="16" stroke-linecap="round" pathLength="100" />
            <!-- 4. u -->
            <path class="sig-stroke sig-u"
              d="M 280 98 L 258 152 Q 256 170 280 150 L 324 92 L 306 144 Q 308 158 342 126"
              fill="none" stroke="white" stroke-width="28" stroke-linecap="round" stroke-linejoin="round" pathLength="100" />
            <!-- 5. i -->
            <path class="sig-stroke sig-i"
              d="M 372 84 L 352 132 Q 356 148 394 114"
              fill="none" stroke="white" stroke-width="28" stroke-linecap="round" stroke-linejoin="round" pathLength="100" />
            <!-- 6. l -->
            <path class="sig-stroke sig-l"
              d="M 394 114 Q 424 62 448 16 L 400 124 Q 402 140 438 112"
              fill="none" stroke="white" stroke-width="30" stroke-linecap="round" stroke-linejoin="round" pathLength="100" />
            <!-- 7. a -->
            <path class="sig-stroke sig-a"
              d="M 490 68 Q 466 64 446 106 Q 440 126 462 118 L 498 76 L 488 114 Q 496 124 538 86"
              fill="none" stroke="white" stroke-width="28" stroke-linecap="round" stroke-linejoin="round" pathLength="100" />
            <!-- 8. Dot on the "i" -->
            <circle class="sig-dot sig-i-dot" cx="386" cy="56" r="22" fill="white" />
            <!-- 9. Exact cubic-aligned signature underline swash -->
            <path class="sig-stroke sig-underline"
              d="M 74 262 C 190 218 332 174 440 168 Q 484 168 484 206"
              fill="none" stroke="white" stroke-width="22" stroke-linecap="round" pathLength="100" />
            <!-- 10. Soft full-frame lock at completion so chrome sparkles bloom cleanly -->
            <rect class="sig-final-fill" x="0" y="0" width="560" height="276" fill="white" />
          </mask>
        </defs>
        <image href="${logoUrl}" x="0" y="0" width="560" height="276" mask="url(#teq-sig-mask)" preserveAspectRatio="xMidYMid meet" />
      </svg>
    </div>
    <div class="teq-splash-skip">Click anywhere to skip</div>
  `

  host.appendChild(splash)

  let dismissed = false
  let autoTimer = 0

  const dismiss = (fast: boolean) => {
    if (dismissed) return
    dismissed = true
    window.clearTimeout(autoTimer)
    window.removeEventListener('keydown', onKey, true)
    splash.classList.add(fast ? 'is-skip' : 'is-leaving')
    window.setTimeout(() => {
      splash.remove()
    }, fast ? 160 : 480)
  }

  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'Meta' || e.key === 'Control' || e.key === 'Alt' || e.key === 'Shift') return
    dismiss(true)
  }

  splash.addEventListener('pointerdown', () => dismiss(true), { once: true })
  window.addEventListener('keydown', onKey, true)

  // Auto-dismiss at exactly 2.0s right as the signature completes.
  autoTimer = window.setTimeout(() => dismiss(false), 2000)
}
