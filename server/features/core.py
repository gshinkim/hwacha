"""Small shared handlers. ping proves the registry; model.info describes the loaded model."""


def ping(ctx, payload):
    return {"pong": True, "echo": payload}


def info(ctx, payload):
    rr = ctx.model()
    return {"floating": list(rr.getFloatingSpeciesIds()), "boundary": list(rr.getBoundarySpeciesIds()),
            "parameters": list(rr.getGlobalParameterIds()), "reactions": list(rr.getReactionIds())}


HANDLERS = {"core.ping": ping, "model.info": info}
