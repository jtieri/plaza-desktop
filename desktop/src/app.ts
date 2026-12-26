import '@web/styles/dist.scss';
import '@ui/styles/ui.scss';
import '@web/styles/app.scss';

import { createPlazaApp } from '@app/bootstrap.ts';
import platform from '@desktop/platform.ts';
import App from '@desktop/App.vue';

createPlazaApp(App, platform).mount('#app');
