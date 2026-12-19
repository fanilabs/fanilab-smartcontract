# Deployment

This guide covers deploying the application to a production environment.

## Prerequisites

Before deploying, ensure you have:

- A server or hosting environment with Node.js 18+ installed
- Access to the repository
- Required environment variables configured (see below)

## Configuration files

The application uses the following configuration files:

| File | Purpose |
| --- | --- |
| `package.json` | Dependencies and scripts |
| `tsconfig.json` | TypeScript configuration |
| `.env.example` | Example environment variables |

Copy `.env.example` to `.env` and fill in the required values:

```bash
cp .env.example .env
```

### Environment variables

| Variable | Description | Required |
| --- | --- | --- |
| `NODE_ENV` | Runtime environment (`production`, `development`) | Yes |
| `PORT` | Port the server listens on | No (default: `3000`) |
| `DATABASE_URL` | Connection string for the database | Yes |

## Build

Build the application before deploying:

```bash
npm ci
npm run build
```

The build output is written to the `dist/` directory.

## Deployment

### Manual deployment

1. Clone the repository on the target server:

   ```bash
   git clone <repository-url>
   cd <repository-name>
   ```

2. Install dependencies and build:

   ```bash
   npm ci
   npm run build
   ```

3. Start the application:

   ```bash
   npm start
   ```

### Using a process manager

For production, run the application with a process manager such as `pm2`:

```bash
npm install -g pm2
pm2 start dist/index.js --name my-app
pm2 save
```

## Deployment artifact retention

Build artifacts and deployment logs are retained according to the following policy:

| Artifact | Retention period | Location |
| --- | --- | --- |
| Build output (`dist/`) | Until the next deployment | Server filesystem |
| Deployment logs | 30 days | `logs/` |
| Release archives | 90 days | Artifact storage |

To clean up old artifacts manually:

```bash
rm -rf dist/
```

> **Note:** Do not delete artifacts that are still referenced by a running deployment.

## Verification

After deployment, verify the application is running:

```bash
curl http://localhost:3000/health
```

A healthy deployment returns a `200 OK` response.

## Rollback

If a deployment fails, roll back to the previous version:

1. Check out the previous release tag:

   ```bash
   git checkout <previous-tag>
   ```

2. Rebuild and restart:

   ```bash
   npm ci
   npm run build
   npm start
   ```

## Troubleshooting

- **Application fails to start:** Check that all required environment variables are set and that the `PORT` is not already in use.
- **Build fails:** Ensure you are using Node.js 18+ and that dependencies are installed with `npm ci`.
- **Health check fails:** Confirm the application is listening on the expected port and that no firewall blocks access.

## See also

- [Translations](../TRANSLATIONS.md)
- [Contributing](../CONTRIBUTING.md)