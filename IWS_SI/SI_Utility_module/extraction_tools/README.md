# SI Extraction Utility

`iws_si_extraction.exe` extracts the logical v3.0.9 sections from a supplied Markdown file and reports its facsimile image links. It is read-only and path-explicit.

```powershell
& .\iws_si_extraction.exe markdown 'D:\SI\Books\CFA_L1_V1\document.md'
```

Output is JSON with `SI_ID`, source checksum, section labels, Section 5.1 text, facsimile Markdown, and image references. Legacy Source Facsimiles headings remain distinct from Post Processing. See [the methodology](../extraction_methodologies/markdown.md).