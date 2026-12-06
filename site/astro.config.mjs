import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://thomasrohde.github.io',
  base: '/vmd',
  trailingSlash: 'always',
  build: {
    assets: '_astro',
  },
});
