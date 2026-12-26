# Two more kinds of document

This is part of the guide, for every format.

| Kind | Facts at the top | Sections |
|---|---|---|
| Invoice | number, date, seller and buyer with address and country, payment due date, payment method, bank account if paid by transfer, total | Items (kind, id, item, qty, unit price, amount) with a total; Payment; Signers |
| Quotation | number, date, valid until, seller, buyer, total | Items (kind, id, item, qty, unit price, amount) with a total; Terms; Signers |

A signer of these two also has a role: `issued-by` or `approved-by` on an invoice, `prepared-by`, `approved-by` or `accepted-by` on a quotation. The kind of a line is `item`, `discount`, `tax`, `shipping` or `other`.

In Tegas the profiles are `invoice@1.0` and `quotation@1.0`, and the section ids are `items`, `payment`, `terms` and `signers`.
