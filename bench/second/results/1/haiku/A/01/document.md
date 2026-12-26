# UAT report: Ferry ticketing app

- **Client:** Example Ferry Lines
- **Vendor:** Sample Tideworks
- **Project:** Ferry ticketing app
- **Version:** 3.7.2
- **Date:** 22 January 2027
- **Test period:** 11 January 2027 to 20 January 2027

## Summary

Testing ran from 11 January 2027 to 20 January 2027 on build 3.7.2. Of the 28 tests, 21 pass, 4 fail, 1 is blocked and 2 are not run.

The four failed tests are FT-05 (group discount starts at 11 people, not 10), FT-07 (the e-wallet payment charged the wallet twice on the second run), FT-14 (3 scans were lost after an offline scanner reconnected) and FT-22 (the daily sales report was IDR 180,000 short on 18 January 2027).

FT-17 is blocked because the crew tablets had not arrived. FT-26 (Indonesian translation) is not run because the translation has not been delivered yet. FT-28 (1,000 bookings in one hour) is not run because there was no load tool on site.

Five defects were logged. Four are open and one is fixed. The fix for DF-02 is expected sometime next week.

## Results

| ID | Scenario | Expected | Actual | Result | Evidence |
|---|---|---|---|---|---|
| FT-01 | Buy a single adult ticket | Should issue a ticket with a code | | pass | single-adult.png |
| FT-02 | Buy a return ticket | Both legs on one code | | pass | return.png |
| FT-03 | Child fare for ages 4 to 11 | Half price | | pass | child-fare.png |
| FT-04 | Senior fare | Asks for the card number | | pass | senior.png |
| FT-05 | Group discount | Group of 10 or more gets 15% off | The discount only showed from 11 people | fail | group-discount.log |
| FT-06 | Pay by bank card | Booking confirmed | | pass | pay-card.png |
| FT-07 | Pay by e-wallet | Booking confirmed | The second run failed; the wallet charged twice | fail | wallet-double.log |
| FT-08 | Declined card | Clear message and no booking | | pass | declined.png |
| FT-09 | Receipt by mail | Arrives within 5 minutes | | pass | receipt-mail.png |
| FT-10 | Add a bicycle to a booking | Fee added | | pass | bicycle.png |
| FT-11 | Scanner reads a ticket from a phone screen | | | pass | scan-phone.png |
| FT-12 | Scanner reads a printed ticket | | | pass | scan-paper.png |
| FT-13 | Ticket scanned twice | Refused the second time | | pass | scan-twice.png |
| FT-14 | Scanner works with no network and syncs later | Works with no network and syncs later | After reconnecting, 3 scans were lost | fail | offline-sync.log |
| FT-15 | Gate display shows seats left | | | pass | gate-seats.png |
| FT-16 | Sailing full | No more tickets sold | | pass | full-sailing.png |
| FT-17 | Crew boards a passenger by name when the phone is dead | | The crew tablets had not arrived | blocked | |
| FT-18 | Cancelled sailing sends a message to all passengers | | | pass | cancel-notice.png |
| FT-19 | Refund a ticket up to 2 hours before sailing | | | pass | refund.png |
| FT-20 | No refund after the limit | | | pass | refund-limit.png |
| FT-21 | Change the date of a ticket | Price difference charged | | pass | change-date.png |
| FT-22 | Daily sales report matches card payments | | The report was IDR 180,000 short on 18 January 2027 | fail | sales-report.csv |
| FT-23 | Manager changes a fare | New fare used from the next booking | | pass | |
| FT-24 | Staff without the manager role | Cannot change fares | | pass | fare-role.png |
| FT-25 | Export the passenger list for the harbour office | | | pass | passengers.csv |
| FT-26 | App in Indonesian, all screens translated | | Translation not delivered yet | not-run | |
| FT-27 | App at 200% text size | | | pass | large-text.png |
| FT-28 | 1,000 bookings in one hour | No errors | No load tool on site | not-run | |

## Defects

| ID | Test | Severity | Status |
|---|---|---|---|
| DF-01 | FT-05 | medium | open |
| DF-02 | FT-14 | critical | open |
| DF-03 | FT-22 | high | open |
| DF-04 | FT-01 | low | fixed |
| DF-05 | FT-07 | critical | open |

- DF-01: the group discount starts at 11 people instead of 10.
- DF-02: offline scans are lost. The fix is expected sometime next week.
- DF-03: the daily sales report is short.
- DF-04: the ticket code is cut off on small screens.
- DF-05: the e-wallet payment charges twice.

## Signers

| Name | Organisation | Role | Email |
|---|---|---|---|
| Jonas Contoh | Sample Tideworks | Delivery lead | jonas@tideworks.example |
| Marta Sample | Example Ferry Lines | Operations manager | |

## Open questions

- The severity of DF-03 is not settled. The tester marked it high. The harbour office mail to Sample Tideworks calls it critical. The table shows high.
- The email address of Marta Sample is not given, so its place is empty.
- FT-23 is marked pass, but no screenshot was saved, so it has no evidence.
- Expected and actual results are not recorded for most tests. Only the result and the evidence are given for them.
