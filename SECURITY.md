# Security policy

## Reporting a vulnerability

Do not open a public issue. Email the maintainer via the contact listed on
https://creatorops-studio.pages.dev and describe the issue, the affected
version, and steps to reproduce. We will acknowledge within 5 business days.

## Scope notes

- This tool reads and writes PDF files you point it at. It never uploads
  anything anywhere: the free build makes zero network calls.
- It never fills digital signature fields, by design.
- It never executes JavaScript or any other embedded code in a PDF.
