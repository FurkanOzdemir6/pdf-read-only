/* The C interface of the reader. Every returned string goes back to free_string. */
#ifndef PDF_OXIDE_H
#define PDF_OXIDE_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PdfDocument PdfDocument;

/*
 * error_code: 0 ok, 1 invalid argument, 2 I/O, 3 damaged file, 4 extraction
 * failed, 5 internal error (a caught panic too), 8 unsupported.
 */
PdfDocument *pdf_document_open_from_bytes(const uint8_t *data, uintptr_t len, int32_t *error_code);
bool pdf_document_is_encrypted(const PdfDocument *handle);
bool pdf_document_authenticate(PdfDocument *handle, const char *password, int32_t *error_code);
int32_t pdf_document_get_page_count(PdfDocument *handle, int32_t *error_code);
/* The text of one page, from 0. */
char *pdf_document_extract_text(PdfDocument *handle, int32_t page_index, int32_t *error_code);
void pdf_document_free(PdfDocument *handle);
void free_string(char *ptr);
/* The most operators read in one content stream; below 0: the default. Gives the old limit. */
int64_t pdf_oxide_set_max_ops_per_stream(int64_t limit);

#ifdef __cplusplus
}
#endif

#endif
