use anchor_lang::prelude::*;
use anchor_spl::token::{self, Approve, Revoke, Transfer, Token, TokenAccount};
declare_id!("8UH378F2k9iXfzdSujg7svkjZuTusW3mTcs6nDVyjN7P");

#[program]
pub mod solsub {
    use super::*;

    pub fn initialize_sub(ctx: Context<InitializeSub>, amount: u64, token: Pubkey, cycle: u32) -> Result<()> {
        let subscription = &mut ctx.accounts.subscription;
        subscription.amount = amount;
        subscription.user = ctx.accounts.user.key();
        subscription.dapp = ctx.accounts.dapp.key();
        subscription.cycle = cycle;
        subscription.token = token;
        subscription.start = Clock::get()?.unix_timestamp;
        subscription.status = SubStatus::Active;
        
        let (authority, bump) = Pubkey::find_program_address(&[b"authority"], ctx.program_id);
        require_keys_eq!(authority, ctx.accounts.program_authority.key(), ErrorCode::InvalidProgramAuthority);
        subscription.authority_bump = bump;
        let cpi_accounts = Approve {
            to: ctx.accounts.user_token.to_account_info(),
            authority: ctx.accounts.user.to_account_info(),
            delegate: ctx.accounts.program_authority.to_account_info(),
        };
        let cpi_program = ctx.accounts.token_program.to_account_info();
        let cpi_ctx = CpiContext::new(cpi_program, cpi_accounts);
        token::approve(cpi_ctx, amount)?;
        Ok(())
    }

    pub fn execute_payment(ctx: Context<ExecutePayment>) -> Result<()> {
        let subscription = &mut ctx.accounts.subscription;
        require!(subscription.status == SubStatus::Active, ErrorCode::InactiveSub);
        let now = Clock::get()?.unix_timestamp;
        require!(now >= subscription.start + subscription.cycle as i64, ErrorCode::CycleNotElapsed);
        let bump = subscription.authority_bump;
        let seeds = &[b"authority", &[bump]];
        let signer_seeds = &[&seeds[..]];
        let cpi_accounts = Transfer {
            from: ctx.accounts.user_token.to_account_info(),
            to: ctx.accounts.dapp_token.to_account_info(),
            authority: ctx.accounts.program_authority.to_account_info(),
        };
        let cpi_program = ctx.accounts.token_program.to_account_info();
        let cpi_ctx = CpiContext::new_with_signer(cpi_program, cpi_accounts, signer_seeds);
        token::transfer(cpi_ctx, subscription.amount)?;
        subscription.start = now;
        Ok(())
    }

    pub fn close_sub(ctx: Context<CloseSub>) -> Result<()> {
        let sub = &mut ctx.accounts.subscription;
        let is_owner_signer = ctx.accounts.user.is_signer && ctx.accounts.user.key() == sub.user;
        require!(sub.status == SubStatus::Expired || is_owner_signer, ErrorCode::ActiveSub);
        let cpi_accounts = Revoke {
            source: ctx.accounts.user_token.to_account_info(),
            authority: ctx.accounts.user.to_account_info(),
        };
        let cpi_program = ctx.accounts.token_program.to_account_info();
        token::revoke(CpiContext::new(cpi_program, cpi_accounts))?;
        sub.status = SubStatus::Expired;
        Ok(())
    }
}

#[account]
pub struct Subscription {
    pub user: Pubkey,
    pub dapp: Pubkey,
    pub amount: u64,
    pub token: Pubkey,
    pub cycle: u32,
    pub start: i64,
    pub status: SubStatus,
    pub authority_bump: u8,
}

#[derive(AnchorDeserialize, AnchorSerialize, Clone, PartialEq, Eq)]
pub enum SubStatus {
    Active,
    Expired,
}

#[derive(Accounts)]
#[instruction(amount: u64, token: Pubkey, cycle: u32)]
pub struct InitializeSub<'info> {
    #[account(
        init,
        payer = user,
        space = 8 + 32 + 32 + 8 + 32 + 4 + 8 + 1 + 1,
        seeds = [b"subscription", user.key().as_ref(), dapp.key().as_ref()],
        bump
    )]
    pub subscription: Account<'info, Subscription>,
    #[account(mut)]
    pub user: Signer<'info>,
    /// CHECK:
    pub dapp: UncheckedAccount<'info>,
    #[account(mut)]
    pub user_token: Account<'info, TokenAccount>,
    /// CHECK:
    #[account(mut)]
    pub program_authority: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

#[derive(Accounts)]
pub struct ExecutePayment<'info> {
    #[account(mut, has_one = dapp)]
    pub subscription: Account<'info, Subscription>,
    pub dapp: UncheckedAccount<'info>,
    #[account(mut)]
    pub user_token: Account<'info, TokenAccount>,
    #[account(mut)]
    pub dapp_token: Account<'info, TokenAccount>,
   
    pub program_authority: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct CloseSub<'info> {
    #[account(mut, close = recipient, has_one = user)]
    pub subscription: Account<'info, Subscription>,
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(mut)]
    pub user_token: Account<'info, TokenAccount>,
    /// CHECK:
    #[account(mut)]
    pub recipient: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
}

#[error_code]
pub enum ErrorCode {
    #[msg("Subscription is inactive")]
    InactiveSub,
    #[msg("Cycle has not elapsed")]
    CycleNotElapsed,
    #[msg("Subscription is still active")]
    ActiveSub,
    #[msg("Invalid program authority PDA provided")]
    InvalidProgramAuthority,
}
