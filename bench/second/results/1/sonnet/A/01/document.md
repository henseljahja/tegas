# UAT report: ferry ticketing app

- **Client:** Example Ferry Lines
- **Vendor:** Sample Tideworks
- **Project:** Ferry ticketing app
- **Version:** 3.7.2
- **Date:** 22 January 2027
- **Test period:** 11 January 2027 to 20 January 2027

## Summary

28 tests are listed for build 3.7.2.

| Result | Tests |
|---|---:|
| pass | 21 |
| fail | 4 |
| blocked | 1 |
| not-run | 2 |
| **Total** | **28** |

- Failed: FT-05, FT-07, FT-14 and FT-22.
- Blocked: FT-17.
- Not run: FT-26 and FT-28.
- Five defects are logged. DF-01, DF-02, DF-03 and DF-05 are open, and DF-04 is fixed.

## Results

### Buying tickets

| ID | Scenario | Expected | Actual | Result | Evidence |
|---|---|---|---|---|---|
| FT-01 | Buy a single adult ticket | A ticket with a code is issued | A ticket with a code was issued | pass | single-adult.png |
| FT-02 | Buy a return ticket | Both legs are on one code | Both legs were on one code | pass | return.png |
| FT-03 | Child fare for ages 4 to 11 | The fare is half price | The fare was half price | pass | child-fare.png |
| FT-04 | Senior fare | The card number is asked for | The card number was asked for | pass | senior.png |
| FT-05 | Group discount | A group of 10 or more gets 15% off | The discount only showed from 11 people | fail | group-discount.log |
| FT-06 | Pay by bank card | The booking is confirmed | The booking was confirmed | pass | pay-card.png |
| FT-07 | Pay by e-wallet | The booking is confirmed | The second run failed: the wallet was charged twice | fail | wallet-double.log |
| FT-08 | Declined card | A clear message is shown and no booking is made | A clear message was shown and no booking was made | pass | declined.png |
| FT-09 | Receipt by mail | The receipt arrives within 5 minutes | The receipt arrived within 5 minutes | pass | receipt-mail.png |
| FT-10 | Add a bicycle to a booking | The fee is added | The fee was added | pass | bicycle.png |

### Boarding

| ID | Scenario | Expected | Actual | Result | Evidence |
|---|---|---|---|---|---|
| FT-11 | Scan a ticket from a phone screen | The scanner reads the ticket | The scanner read the ticket | pass | scan-phone.png |
| FT-12 | Scan a printed ticket | The scanner reads the ticket | The scanner read the ticket | pass | scan-paper.png |
| FT-13 | Scan a ticket twice | The second scan is refused | The second scan was refused | pass | scan-twice.png |
| FT-14 | Scan with no network | The scanner works offline and syncs later | 3 scans were lost after reconnecting | fail | offline-sync.log |
| FT-15 | Gate display | The seats left are shown | The seats left were shown | pass | gate-seats.png |
| FT-16 | Full sailing | No more tickets are sold | No more tickets were sold | pass | full-sailing.png |
| FT-17 | Board a passenger by name when the phone is dead | Crew can board the passenger by name | Blocked: the crew tablets had not arrived | blocked |  |
| FT-18 | Cancelled sailing | A message is sent to all passengers | A message was sent to all passengers | pass | cancel-notice.png |

### Office

| ID | Scenario | Expected | Actual | Result | Evidence |
|---|---|---|---|---|---|
| FT-19 | Refund up to 2 hours before sailing | The ticket is refunded | The ticket was refunded | pass | refund.png |
| FT-20 | Refund after the 2-hour limit | No refund is given | No refund was given | pass | refund-limit.png |
| FT-21 | Change the date of a ticket | The price difference is charged | The price difference was charged | pass | change-date.png |
| FT-22 | Daily sales report | The report matches the card payments | The report was IDR 180,000 short on 18 January 2027 | fail | sales-report.csv |
| FT-23 | Manager changes a fare | The new fare is used from the next booking | The new fare was used from the next booking | pass |  |
| FT-24 | Fare change by staff without the manager role | The fare cannot be changed | The fare could not be changed | pass | fare-role.png |
| FT-25 | Export the passenger list for the harbour office | The list is exported | The list was exported | pass | passengers.csv |
| FT-26 | App in Indonesian | All screens are translated | Not run: the translation was not delivered yet | not-run |  |
| FT-27 | App at 200% text size | The app works | The app worked | pass | large-text.png |
| FT-28 | 1,000 bookings in one hour | There are no errors | Not run: there was no load tool on site | not-run |  |

## Defects

| ID | Description | Test | Severity | Status |
|---|---|---|---|---|
| DF-01 | Group discount starts at 11 people | FT-05 | medium | open |
| DF-02 | Offline scans are lost | FT-14 | critical | open |
| DF-03 | Sales report is short | FT-22 | | open |
| DF-04 | Ticket code is cut off on small screens | FT-01 | low | fixed |
| DF-05 | E-wallet charged twice | FT-07 | critical | open |

The fix for DF-02 is expected sometime next week.

## Signers

| Name | Organisation | Role | Email |
|---|---|---|---|
| Jonas Contoh | Sample Tideworks | Delivery lead | jonas@tideworks.example |
| Marta Sample | Example Ferry Lines | Operations manager | |

## Open questions

- **Severity of DF-03:** the tester marked it `high`, but the harbour office mail calls it `critical`. This is not settled, so the severity is left empty.
- **Evidence for FT-23:** the test is marked `pass`, but the screenshot was not saved.
- **Email of Marta Sample:** the address is not given.
- **Fix date for DF-02:** "sometime next week" is not a definite date, and the week it is counted from is not stated.
