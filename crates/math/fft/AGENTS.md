# Fourier transforms

Follow [0001](docs/adr/0001-fourier-transforms.md). Keep planning and twiddles
local. Test table reuse, scratch lengths, error atomicity and both allocation
and deallocation on valid and rejected paths. Keep rustfft development-only.
[Small transforms](docs/adr/0002-small-transforms.md) are outside the current API.
