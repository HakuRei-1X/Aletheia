# Private Céline safety inbox

No inbox is connected in the default build. Reporters can review the exact fields and copy them. The optional receiver is for the Studio maintainer. It has no public read API. It does not route reports to Microsoft, another vendor or a public issue tracker.

1. On a server you control, set CELINE_INBOX to a private absolute directory outside any web root. Restrict the account and directory to authorized reviewers. Use Node 22 or later to run `node tools/celine-inbox/receiver.mjs`.
2. Put a TLS reverse proxy in front of the loopback listener on port 8096. Forward only POST /v1/celine-reports, limit bodies to 8 KiB and apply request rate limits, timeouts and disk quotas. Keep report bodies out of logs. Publish the destination, handling policy, retention period and contact before distribution. Review and delete reports on that schedule. Treat all reports as untrusted plain text.
3. Set SL_ENVY_REPORT_HOST at Rust build time to the public hostname only. No path, credential or webhook URL. Build Studio again. Test with a synthetic report and verify its 32-character receipt matches the file in the private directory. Verify the copy fallback when offline.
4. Run `node --test tools/celine-inbox/receiver.test.mjs` for the local write and access checks.

Only a click on Send report submits the version, category, context and user-written note. Network peers can see the source IP. There are no silent retries. A lost receipt can mean the report arrived even if the client could not confirm delivery.
