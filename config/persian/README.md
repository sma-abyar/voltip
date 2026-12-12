# Optional Persian normalization

Open Rules → Import TOML, paste normalization.toml, and choose Merge. The existing native rules pipeline applies these corrections to finalized segments as they are inserted, and to final transcripts, entirely offline. Every imported rule has an enable switch and editor. The normalization file converts Arabic ي/ك and removes accidental spaces around an existing ZWNJ. It never guesses word morphology or adds a نیم‌فاصله. Punctuation rules start disabled.

Optionally merge either digits-persian.toml or digits-english.toml. Do not enable both styles: opposite rules would undo each other. Digit conversion is global; disable it when dictating code, identifiers or exact quotations. English words, acronyms, punctuation outside the selected rules, and existing ZWNJ remain unchanged. Use the existing dictionary for custom vocabulary and the Rules Test run to preview corrections before enabling them.

These are optional importable presets, not a new automatic setting. No personal rules or settings are overwritten by installation.
