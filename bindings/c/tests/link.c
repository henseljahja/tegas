/* The smallest program that uses the library, to try a link line with. */
#include <stdio.h>
#include <string.h>

#include "tegas.h"

int main(void) {
    const char *request = "{\"op\":\"fmt\",\"document\":\"\"}";
    uint64_t number = tegas_call((const uint8_t *)request, strlen(request));
    size_t length;
    const uint8_t *answer = tegas_answer(number, &length);
    fwrite(answer, 1, length, stdout);
    putchar('\n');
    return tegas_free(number) == 1 ? 0 : 1;
}
