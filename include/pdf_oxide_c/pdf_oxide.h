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
 * error_code: 0 ok, 1 invalid argument or a password is needed (see
 * pdf_document_is_encrypted), 2 I/O, 3 damaged file, 4 extraction failed,
 * 5 internal error (a caught panic too), 8 unsupported.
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

/*
 * A page as a picture, for OCR. Only in a build with the feature "rendering".
 * RGBA, 8 bits each, row by row from the top left: width * height * 4 bytes.
 * dpi 0 or less: 150. A picture has at most 16 million pixels; a bigger page
 * gets a lower dpi, so use out_width and out_height, not your own sum.
 */
typedef struct RenderedImage RenderedImage;
RenderedImage *pdf_render_page_raw(PdfDocument *handle, int32_t page_index, int32_t dpi, int32_t *out_width, int32_t *out_height, int32_t *error_code);
/* A copy of the bytes; it goes back to free_bytes. */
uint8_t *pdf_get_rendered_image_data(const RenderedImage *image, int32_t *data_len, int32_t *error_code);
void pdf_rendered_image_free(RenderedImage *image);
void free_bytes(uint8_t *ptr);

#ifdef __cplusplus
}
#endif

#endif
