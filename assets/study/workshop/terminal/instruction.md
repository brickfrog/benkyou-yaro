Write a POSIX shell script in report.sh. Read tab-separated lines from standard input. Each line has a status, one tab and a book title. There is no header. Every line ends in a newline.

Print only the titles with status late. Print each title once, one per line, in ascending byte order (LC_ALL=C). Keep the full title, including internal spaces and punctuation. Titles contain no tabs. Print nothing if no book is late.

Run uses sample.tsv. The output should be

Kindred
The Left Hand of Darkness
