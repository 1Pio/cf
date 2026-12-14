# Security and privacy

cƒ records your screen and microphone, so bugs that leak content matter more than most. If you find one, please report it privately through [GitHub's private vulnerability reporting](https://github.com/1Pio/cf/security/advisories/new) instead of opening a public issue.

Examples worth reporting:

- cƒ records a display, window or audio it should not, or keeps media after its retention period.
- Its own windows (library, preview, eyes, pen) appear in a recording.
- Anything that sends data off the Mac. cƒ itself makes no network requests. Only `scripts/setup-speech.sh` downloads the optional speech model and runtime, each checked against a pinned SHA-256 digest.

Please include your macOS version, how to reproduce it and what you expected. You'll get a reply within a week.
