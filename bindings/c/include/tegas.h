/* The C ABI of Tegas. Signatures are previews. Do not use them for real
 * sign-offs.
 *
 * One request in, one answer out, both UTF-8 JSON. The requests and answers are
 * listed in crates/tegas-api/README.md. Every content of a file is base64.
 *
 *   uint64_t n = tegas_call((const uint8_t *)json, strlen(json));
 *   size_t length;
 *   const uint8_t *bytes = tegas_answer(n, &length);
 *   ... copy or use the `length` bytes ...
 *   tegas_free(n);
 *
 * Rules:
 * - `request` is NULL, or points to `length` readable bytes that do not change
 *   during the call. A length that is longer than your buffer cannot be noticed
 *   and is undefined behaviour. No zero byte at the end is needed or looked for.
 * - A NULL request, bytes that are not UTF-8, or a length over 300 MiB give an
 *   answer with "exit-code":2 and an "error".
 * - Every number from tegas_call is yours until you give it to tegas_free. Free
 *   each one, or its memory stays.
 * - Answers have no zero byte at the end. Read exactly `length` bytes.
 * - The bytes of tegas_answer stay valid until tegas_free of that number. Do
 *   not change or free them yourself.
 * - For a number that is unknown or already freed, tegas_answer gives NULL and
 *   length 0, and tegas_free gives 0. Numbers are never used again.
 * - If `length` of tegas_answer is NULL, the result is NULL.
 * - All functions may be called from several threads at once. Do not free a
 *   number while another thread still reads its bytes.
 * - A panic inside does not cross into your code: the answer has "exit-code":2.
 *   Running out of memory ends the process.
 */
#ifndef TEGAS_H
#define TEGAS_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

uint64_t tegas_call(const uint8_t *request, size_t length);
const uint8_t *tegas_answer(uint64_t number, size_t *length);
int32_t tegas_free(uint64_t number);

#ifdef __cplusplus
}
#endif
#endif
